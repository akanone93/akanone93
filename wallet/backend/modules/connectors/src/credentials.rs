// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Credentials as the gate reports them. The value exists only in the gate: nothing here can
//! carry, store or show it (`CNX-070` to `CNX-073`, `CNX-077`).

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use serde_json::json;

use crate::decode::parsed;
use crate::fault::{Fault, halt};
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, CredentialReport, GateAnswer};
use crate::queries::{CredentialJson, FindRegistration, PutCredential, StepDown, TellCredential};
use crate::records::uuid;
use crate::registry::{Change, locked_health, read_json, set_health};
use crate::send::millis;
use crate::tell::tell;
use crate::{
    ConnectorCredential, ConnectorCredentialExpiring, ConnectorError, ConnectorEvent,
    ConnectorHealthReason as Reason, ConnectorHealthState as State, RotateCredentialRequest, op,
};

const DAY: i64 = 86_400_000;

fn row_of(report: &CredentialReport) -> String {
    json!({"name": report.name, "format": report.format, "fingerprint": report.fingerprint,
        "state": report.state.code(), "valid_from": report.valid_from.map(millis),
        "expires_at": report.expires_at.map(millis),
        "tested_at": report.tested_at.map(millis), "change_id": report.change_id})
    .to_string()
}

/// Stores what the gate reports about one credential.
async fn keep(tx: &mut Tx<'_>, connector: &str, report: &CredentialReport) -> Result<(), Fault> {
    if report.state.code() == "current" {
        let key = (connector, report.name.as_str(), report.fingerprint.as_str());
        tx.run::<StepDown>(key).await?;
    }
    tx.run::<PutCredential>((connector, &row_of(report)))
        .await?;
    Ok(())
}

impl ConnectorModule {
    /// Asks the gate for a change and keeps what it reports. The gate checks the signatures of
    /// the change itself and refuses without them.
    pub(crate) async fn rotate(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::RotateCredential>,
        request: RotateCredentialRequest,
    ) -> Result<ConnectorCredential, Halt<ConnectorError>> {
        let connector = request.connector_id.as_str();
        let name = request.name.as_str();
        let change = request.change_id.to_string();
        self.registered(ctx, connector).await.map_err(halt)?;
        let program = self.ports().program(connector);
        let program = program.ok_or(ConnectorError::ConnectorClosed { next_opening: None })?;
        let asked = program.change_credential(
            connector.to_owned(),
            name.to_owned(),
            request.action,
            change.clone(),
        );
        let answered = tokio::time::timeout(CHECK_TIME, asked).await.ok().flatten();
        let report = match answered {
            // Whether the gate has done it is not known until its next report.
            None => return Err(Self::unknown(self.new_row(), None)),
            Some(GateAnswer::Unsigned) => {
                self.ports().alarm(connector, Alarm::CredentialUnsigned);
                return Err(ConnectorError::SignatureMissing.into());
            }
            Some(GateAnswer::Refused) => return Err(ConnectorError::CredentialRefused.into()),
            Some(GateAnswer::Done(report)) => report,
        };
        let change = change.as_str();
        let boundary = Boundary::new("connector.Rotate", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.RotateCredential"), |tx| {
            let report = &report;
            Box::pin(async move {
                keep(tx, connector, report).await?;
                let key = (connector, name, Some(change));
                let text = tx.optional::<CredentialJson>(key).await?.and_then(|r| r.0);
                read_json(&text.ok_or(Fault::Damaged)?)
            })
        });
        done.await.map_err(halt)
    }

    pub(crate) async fn registered(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(
                async move { Ok::<_, Fault>(rx.optional::<FindRegistration>((connector,)).await?) },
            )
        });
        found.await?.ok_or(ConnectorError::ConnectorUnknown)?;
        Ok(())
    }

    /// Reads what the gate holds and publishes `connector.credentialExpiring` once at each
    /// step of the warning, and once when no second credential is prepared (`CNX-072`).
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn watch_credentials(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<(), kit_contract::Refusal<ConnectorError>> {
        self.watched(ctx, connector)
            .await
            .map_err(crate::fault::refusal)
    }

    async fn watched(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        let Some(program) = self.ports().program(connector) else {
            return Ok(());
        };
        let asked = program.credentials(connector.to_owned());
        let Some(reports) = tokio::time::timeout(CHECK_TIME, asked).await.ok().flatten() else {
            return Ok(());
        };
        let steps = self.ports().settings().credential_warning.clone();
        let now = self.0.clock.now();
        let boundary = Boundary::new("connector.Watched", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.WatchCredentials"), |tx| {
            let (reports, steps) = (&reports, &steps);
            Box::pin(async move {
                for report in reports {
                    keep(tx, connector, report).await?;
                    self.warn(tx, connector, report, (reports, steps), now)
                        .await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await
    }

    async fn warn(
        &self,
        tx: &mut Tx<'_>,
        connector: &str,
        report: &CredentialReport,
        (all, steps): (&[CredentialReport], &[u32]),
        now: Instant,
    ) -> Result<(), Fault> {
        if report.state.code() != "current" {
            return Ok(());
        }
        let left = report.expires_at.map(|end| {
            millis(end)
                .saturating_sub(millis(now))
                .div_euclid(DAY)
                .max(0)
        });
        let days = u32::try_from(left.unwrap_or(0)).unwrap_or(u32::MAX);
        let step = left.and_then(|_| steps.iter().copied().filter(|s| days <= *s).min());
        let lacking = report.second_possible
            && !all
                .iter()
                .any(|o| o.name == report.name && o.state.code() == "prepared");
        let step = step.and_then(|s| i32::try_from(s).ok());
        for step in step.into_iter().chain(lacking.then_some(-1)) {
            let key = (
                connector,
                report.name.as_str(),
                report.fingerprint.as_str(),
                step,
            );
            if tx.run::<TellCredential>(key).await? == 0 {
                continue;
            }
            let event = ConnectorEvent::CredentialExpiring(ConnectorCredentialExpiring {
                connector_id: parsed(connector)?,
                name: parsed(&report.name)?,
                days_left: days,
            });
            tell(tx, uuid(self.new_row()), &event).await?;
        }
        Ok(())
    }
}

impl ConnectorModule {
    /// Closes a connector whose credential was refused; a paused one stays paused.
    pub(crate) async fn close_for_credential(
        &self,
        tx: &mut Tx<'_>,
        connector: &str,
    ) -> Result<(), Fault> {
        let (held, ..) = locked_health(tx, connector).await?;
        if held.0 == State::Paused {
            return Ok(());
        }
        let change = Change {
            connector,
            state: State::Closed,
            reason: Some(Reason::Credential),
            counts: (0, 0),
            by: "connector",
            hold: false,
        };
        set_health(tx, held, change, self.now()).await
    }
}
