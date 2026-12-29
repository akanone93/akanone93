// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way to the functions of the database that keep the rules of comparison, orders and
//! positions, and the work that waits for the part `worker`.

use kit_contract::Wire;
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::module::{SettlementModule, cause, publish, rows};
use crate::ports::Outside;
use crate::queries::{Change, Reading};
use crate::sides::Errand;
use crate::{SettlementError, SettlementEvent};

pub(crate) const DAMAGED: Fault = Fault::Damaged("answer");

pub(crate) fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, Fault> {
    value.get(name).and_then(Value::as_str).ok_or(DAMAGED)
}

pub(crate) fn number(value: &Value, name: &str) -> Result<i64, Fault> {
    value.get(name).and_then(Value::as_i64).ok_or(DAMAGED)
}

/// Sets a member of what a function is given.
pub(crate) fn put(given: &mut Value, name: &str, what: impl Into<Value>) {
    if let Some(members) = given.as_object_mut() {
        members.insert(name.to_owned(), what.into());
    }
}

pub(crate) fn wire<A: Wire>(value: Value) -> Result<A, Fault> {
    A::accept(value).map_err(|_| DAMAGED)
}

fn event(told: &Value) -> Result<SettlementEvent, Fault> {
    let data = told.get("data").cloned().ok_or(DAMAGED)?;
    Ok(match text(told, "type")? {
        "exceptionOpened" => SettlementEvent::ExceptionOpened(wire(data)?),
        "exceptionResolved" => SettlementEvent::ExceptionResolved(wire(data)?),
        "reconciliationFinished" => SettlementEvent::ReconciliationFinished(wire(data)?),
        "positionChanged" => SettlementEvent::PositionChanged(wire(data)?),
        _ => return Err(DAMAGED),
    })
}

/// Runs a change in this transaction and publishes what it says.
pub(crate) async fn change(
    tx: &mut Tx<'_>,
    name: &str,
    request: &Value,
    given: &Value,
) -> Result<Value, Fault> {
    let (request, given) = (request.to_string(), given.to_string());
    let params = (name, &*request, &*given);
    let (answer, events) = tx.optional::<Change>(params).await?.ok_or(DAMAGED)?;
    let events: Value =
        serde_json::from_str(events.as_deref().unwrap_or("[]")).map_err(|_| DAMAGED)?;
    for told in events.as_array().into_iter().flatten() {
        publish(tx, text(told, "subject")?, &event(told)?).await?;
    }
    serde_json::from_str(answer.as_deref().unwrap_or("null")).map_err(|_| DAMAGED)
}

fn errand(due: &Value) -> Result<Errand, Fault> {
    let what = due.get("what").ok_or(DAMAGED)?;
    let own = |name| text(what, name).map(str::to_owned);
    let yes = |name| what.get(name).and_then(Value::as_bool).unwrap_or(false);
    Ok(match text(due, "task")? {
        "queue_put" => Errand::QueuePut {
            exception: own("exceptionId")?,
            kind: own("kind")?,
            due_at: own("dueAt")?,
            charged: yes("charged"),
        },
        "queue_withdraw" => Errand::QueueWithdraw {
            exception: own("exceptionId")?,
        },
        "alert" => Errand::Alert {
            reason: own("reason")?,
            about: own("exceptionId").or_else(|_| own("counterparty"))?,
            highest: yes("highest"),
        },
        "report" => Errand::Report {
            movement: own("movementId")?,
            executed: yes("executed"),
            evidence: own("evidence")?,
        },
        _ => return Err(DAMAGED),
    })
}

impl<O: Outside> SettlementModule<O> {
    /// Runs one change in a transaction of its own.
    pub(crate) async fn note(
        &self,
        ctx: &mut Context,
        why: &'static str,
        (name, request, given): (&'static str, &Value, &Value),
    ) -> Result<Value, Fault> {
        self.stops.point()?;
        self.boundaries
            .step_boundary(Boundary::new(why, "note", Moment::BeforeChange));
        let done = ctx
            .transaction_boxed(cause(why), |tx| {
                Box::pin(async move { change(tx, name, request, given).await })
            })
            .await?;
        self.stops.point()?;
        Ok(done)
    }

    pub(crate) async fn look_up(
        &self,
        ctx: &mut Context,
        name: &str,
        request: &Value,
        given: &Value,
    ) -> Result<Value, Fault> {
        let (request, given) = (request.to_string(), given.to_string());
        let found = rows!(ctx, Reading, (name, request.as_str(), given.as_str()))?.pop();
        let found = found.and_then(|row| row.0);
        serde_json::from_str(found.as_deref().unwrap_or("null")).map_err(|_| DAMAGED)
    }

    /// Rows of one kind of waiting work.
    pub(crate) async fn due(&self, ctx: &mut Context, what: &str) -> Result<Vec<Value>, Fault> {
        let given = json!({"at": self.clock.now().to_string()});
        let found = self
            .look_up(ctx, "due", &json!({"what": what}), &given)
            .await?;
        Ok(found.as_array().cloned().unwrap_or_default())
    }

    /// All that waits: runs, orders, errands, proposals and what is overdue. What fails comes
    /// again with the next run.
    ///
    /// # Errors
    /// `BatchState` if the database did not answer.
    pub async fn tend(&self, ctx: &mut Context) -> Result<(), SettlementError> {
        self.tended(ctx)
            .await
            .map_err(|_| SettlementError::BatchState)
    }

    async fn tended(&self, ctx: &mut Context) -> Result<(), Fault> {
        let mut failed = None;
        for due in self.due(ctx, "runs").await? {
            failed = self.proceed(ctx, text(&due, "id")?).await.err().or(failed);
        }
        for due in self.due(ctx, "postings").await? {
            failed = self.carry_out(ctx, &due).await.err().or(failed);
        }
        if let Some(day) = self.outside.business_day().await {
            let given = json!({"at": self.clock.now().to_string(), "day": day});
            let work = ("remind", &Value::Null, &given);
            self.note(ctx, "settlement.Remind", work).await?;
            failed = self.propose(ctx, &day).await.err().or(failed);
        }
        self.run_errands(ctx).await?;
        failed.map_or(Ok(()), Err)
    }

    /// Each errand has a name that is the same on every try.
    pub(crate) async fn run_errands(&self, ctx: &mut Context) -> Result<(), Fault> {
        for due in self.due(ctx, "errands").await? {
            let name = format!("{}/{}", text(&due, "task")?, text(&due, "name")?);
            let work = if text(&due, "task")? == "put_statement" {
                self.backing(ctx, &due).await?
            } else {
                errand(&due)?
            };
            self.stops.point()?;
            let good = self.outside.errand(&name, &work).await.is_ok();
            let request = json!({"row": text(&due, "row")?, "good": good});
            let given = json!({"at": self.clock.now().to_string()});
            let work = ("errand_done", &request, &given);
            self.note(ctx, "settlement.ErrandDone", work).await?;
        }
        Ok(())
    }

    async fn backing(&self, ctx: &mut Context, due: &Value) -> Result<Errand, Fault> {
        let what = due.get("what").ok_or(DAMAGED)?;
        let found = self.look_up(ctx, "backing", what, &Value::Null).await?;
        let items = found
            .get("items")
            .and_then(Value::as_array)
            .ok_or(DAMAGED)?;
        let item = |item: &Value| {
            let debit = text(item, "side")? == "debit";
            Ok((number(item, "position")?, debit, number(item, "amount")?))
        };
        Ok(Errand::PutStatement {
            items: items.iter().map(item).collect::<Result<_, Fault>>()?,
            statement: Box::new(wire(found.get("statement").cloned().ok_or(DAMAGED)?)?),
        })
    }
}
