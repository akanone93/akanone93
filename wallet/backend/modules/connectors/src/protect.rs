// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Breakers, stop orders, pausing and the state after a restore (`CNX-033` to `CNX-039`).

use core::time::Duration;

use kit_contract::Refusal;
use kit_db::{At, Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use serde_json::json;

use crate::fault::{Fault, refusal};
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, Exchange, HealthWord};
use crate::queries::{
    AddStop, DueProbes, FindStatus, MainBlocked, PauseAll, SetBreaker, SkipNumbers, Tally, Told,
};
use crate::records::{Facts, facts};
use crate::registry::{Change, locked_health, read_json, set_health};
use crate::send::millis;
use crate::{
    ConnectorError, ConnectorHealthReason as Reason, ConnectorHealthState as State,
    ConnectorStatus, PauseRequest, ResumeRequest,
};

async fn status_in(tx: &mut Tx<'_>, connector: &str) -> Result<ConnectorStatus, Fault> {
    let text = tx
        .optional::<FindStatus>((connector,))
        .await?
        .and_then(|r| r.0);
    read_json(&text.ok_or(ConnectorError::ConnectorUnknown)?)
}

impl ConnectorModule {
    /// Counts a request without money for its minute (`CNX-026`).
    pub(crate) async fn counted(
        &self,
        ctx: &mut Context,
        exchange: &Exchange,
    ) -> Result<bool, Fault> {
        let (connector, operation) = (&exchange.connector_id, &exchange.operation);
        let boundary = Boundary::new("connector.Counted", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let found = ctx.transaction_boxed(Cause::operation("connector.SendCall"), |tx| {
            Box::pin(async move { facts(tx, connector, operation).await })
        });
        let most = found.await?.json.number("per_minute")?;
        let most = u32::try_from(most).map_err(|_| Fault::Damaged)?;
        Ok(self.count(connector, operation, most))
    }

    /// Opens the breaker of an operation when its failures reach a limit; the breaker of a main
    /// operation closes the connector with it (`CNX-033`).
    pub(crate) async fn tally(
        &self,
        tx: &mut Tx<'_>,
        connector: &str,
        operation: &str,
        failed: bool,
        found: &Facts,
    ) -> Result<(), Fault> {
        if !failed {
            return Ok(());
        }
        let settings = self.ports().settings();
        let now = self.0.clock.now();
        let ms = |time: Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        let limits = json!({"now": millis(now), "percent": settings.breaker_percent,
            "calls": settings.breaker_calls, "window_ms": ms(settings.breaker_window),
            "in_row": settings.breaker_row, "pause_ms": ms(settings.breaker_pause)});
        let params = (connector, operation, &*limits.to_string());
        let opened = tx.optional::<Tally>(params).await?.is_some();
        if opened && !operation.starts_with("target:") && found.json.flag("main") {
            let (health, ..) = locked_health(tx, connector).await?;
            if matches!(health.0, State::Healthy | State::Degraded) {
                let change = Change {
                    connector,
                    state: State::Closed,
                    reason: Some(Reason::Breaker),
                    counts: (0, 0),
                    by: "system",
                    hold: false,
                };
                set_health(tx, health, change, At(now)).await?;
            }
        }
        Ok(())
    }

    /// Sends one health check for each blocked operation whose pause is over, and nothing else
    /// (`CNX-034`). Enough good ones in a row close the breaker, a bad one doubles the pause.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn probe(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<(), Refusal<ConnectorError>> {
        self.probed(ctx, connector).await.map_err(refusal)
    }

    async fn probed(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        let now = self.now();
        let due = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<DueProbes>((connector, now)).await?) })
        });
        for (operation, pause, good) in due.await? {
            let Some(program) = self.ports().program(connector) else {
                return Ok(());
            };
            let waited = tokio::time::timeout(CHECK_TIME, program.health()).await;
            let ok = waited
                .ok()
                .flatten()
                .is_some_and(|a| a.state == HealthWord::Ok);
            let good = if ok { good.saturating_add(1) } else { 0 };
            self.set_probe(ctx, connector, &operation, (ok, good, pause))
                .await?;
        }
        Ok(())
    }

    async fn set_probe(
        &self,
        ctx: &mut Context,
        connector: &str,
        operation: &str,
        (ok, good, pause): (bool, i32, i64),
    ) -> Result<(), Fault> {
        let settings = self.ports().settings();
        let now = At(self.0.clock.now());
        let longest = i64::try_from(settings.breaker_longest.as_millis()).unwrap_or(i64::MAX);
        let done = good >= settings.breaker_probes;
        let pause = if ok {
            pause
        } else {
            pause.saturating_mul(2).min(longest)
        };
        let next = if ok {
            now
        } else {
            now.later(Duration::from_millis(u64::try_from(pause).unwrap_or(0)))
        };
        let boundary = Boundary::new("connector.SetProbe", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let end = ctx.transaction_boxed(Cause::operation("connector.Probe"), |tx| {
            Box::pin(async move {
                let mut set = async |state: &str| {
                    let next = (state != "passing").then_some(next);
                    let row = (connector, operation, state, pause, good, next, now);
                    tx.run::<SetBreaker>(row).await
                };
                // The table draws every change through `probing`.
                set("probing").await?;
                if done {
                    set("passing").await?;
                } else if !ok {
                    set("blocking").await?;
                }
                Ok::<_, Fault>(())
            })
        });
        end.await
    }

    /// Takes a stop order of the watch. It acts on every instance with the commit, on nothing
    /// that has left, and is confirmed by its number (`CNX-038`).
    ///
    /// # Errors
    /// `WLT-1620` for an order that is not proven or that lifts, and an unavailable database.
    pub async fn stop(
        &self,
        ctx: &mut Context,
        statement: &str,
    ) -> Result<u64, Refusal<ConnectorError>> {
        let order = self.ports().trust().stop(statement, self.0.clock.now());
        let (number, scope, until) = order.ok_or(ConnectorError::SenderNotProven)?;
        let until = until
            .and_then(|at| i64::try_from(at).ok())
            .and_then(|at| Instant::from_unix_millis(at).ok())
            .map(At);
        let row = i64::try_from(number).map_err(|_| refusal(Fault::Damaged))?;
        let scope = scope.as_str();
        let boundary = Boundary::new("connector.Stop", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.Stop"), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<AddStop>((row, scope, until)).await?) })
        });
        done.await.map_err(refusal)?;
        self.tell_stop(ctx, scope, statement)
            .await
            .map_err(refusal)?;
        Ok(number)
    }

    /// Hands the signed order to the programs that it concerns, which hand it to their gates
    /// (`CNX-038`). Each proves it itself; one that does not confirm is reported.
    async fn tell_stop(
        &self,
        ctx: &mut Context,
        scope: &str,
        statement: &str,
    ) -> Result<(), Fault> {
        let told = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Told>((scope,)).await?) })
        });
        for (connector,) in told.await? {
            let took = match self.ports().program(&connector) {
                Some(program) => {
                    let told = program.stop(statement.to_owned());
                    tokio::time::timeout(CHECK_TIME, told).await == Ok(true)
                }
                None => false,
            };
            if !took {
                self.ports().alarm(&connector, Alarm::StopNotTold);
            }
        }
        Ok(())
    }

    /// Pauses every connector with held callbacks and skips a million request numbers. It runs
    /// after a restore of the database, before anything is sent (`CNX-037`).
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn restored(&self, ctx: &mut Context) -> Result<(), Refusal<ConnectorError>> {
        let now = self.now();
        let boundary = Boundary::new("connector.Restored", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.Restored"), |tx| {
            Box::pin(async move {
                tx.run::<PauseAll>((now,)).await?;
                tx.run::<SkipNumbers>(()).await?;
                Ok::<_, Fault>(())
            })
        });
        done.await.map_err(refusal)
    }

    /// One person stops a connector at once (`CNX-039`).
    pub(crate) async fn paused(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        request: PauseRequest,
    ) -> Result<ConnectorStatus, Fault> {
        let connector = request.connector_id.as_str();
        let (health, ..) = locked_health(tx, connector).await?;
        let change = Change {
            connector,
            state: State::Paused,
            reason: Some(Reason::Staff),
            counts: (0, 0),
            by,
            hold: request.hold_callbacks,
        };
        set_health(tx, health, change, self.now()).await?;
        status_in(tx, connector).await
    }

    /// Opens a paused connector again, as `closed` until a health check says more. The request
    /// layer has seen two people. A stop order stays in force.
    pub(crate) async fn resumed(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        request: &ResumeRequest,
    ) -> Result<ConnectorStatus, Fault> {
        let connector = request.connector_id.as_str();
        let (health, ..) = locked_health(tx, connector).await?;
        if health.0 != State::Paused {
            return Err(ConnectorError::IllegalState.into());
        }
        let blocked = tx.optional::<MainBlocked>((connector,)).await?.is_some();
        let change = Change {
            connector,
            state: State::Closed,
            reason: blocked.then_some(Reason::Breaker),
            counts: (0, 0),
            by,
            hold: false,
        };
        set_health(tx, health, change, self.now()).await?;
        status_in(tx, connector).await
    }
}
