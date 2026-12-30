// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A release of the configuration: all its connectors take effect in one step (`CNX-111`), and
//! one with open work is not retired (`CNX-112`). Nothing takes effect without the signatures
//! of two people over it (`CNX-104`) and the checks of §15.2 (`CNX-101`).

use std::collections::BTreeSet;

use kit_contract::{Code, Refusal, UuidText, Value};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use proofs::Word as _;
use serde_json::json;

use crate::checks::{addresses, findings, list, part, supplier_named, text};
use crate::contract::NEEDED;
use crate::decode::parsed;
use crate::evidence::{Signed, behaviour_hash};
use crate::fault::{Fault, refusal};
use crate::module::{CHECK_TIME, ConnectorModule, hex};
use crate::queries::{
    ActiveTypes, AddHealth, DropOperations, InForce, OpenWork, ProvingReport, PutOperations,
    PutRegistration, SetUse,
};
use crate::records::uuid;
use crate::registry::{OperationSpec, Registration, read_json};
use crate::tell::tell;
use crate::{
    ConnectorActivated, ConnectorCredentialState, ConnectorError, ConnectorEvent, ConnectorReport,
    ConnectorRetired, ConnectorUse,
};

/// How long a credential must still be valid when its connector is activated.
const CREDENTIAL_LEFT_MS: i64 = 7 * 86_400_000;

/// One connector of a release that has passed every check outside the database.
struct Checked {
    registration: Registration,
    r#use: ConnectorUse,
    /// The name of the program in its manifest, which a report carries.
    name: String,
    simulator: bool,
    behaviour: String,
}

/// The connector that another of the release replaces: it shares a type and drains or retires.
fn replaced(checked: &[Checked], one: &Registration) -> Option<String> {
    let leaving = checked.iter().find(|c| {
        matches!(c.r#use, ConnectorUse::Draining | ConnectorUse::Retired)
            && c.registration.connector_id != one.connector_id
            && c.registration.types.iter().any(|t| one.types.contains(t))
    });
    leaving.map(|c| c.registration.connector_id.clone())
}

fn invalid(findings: &[&str]) -> Fault {
    let findings = findings
        .iter()
        .filter_map(|f| Code::parse(f).ok())
        .collect();
    ConnectorError::ConnectorDocumentInvalid { findings }.into()
}

impl ConnectorModule {
    /// Takes over a registration that the release of the configuration has put in force, with
    /// its use. A connector begins `prepared` and `closed`.
    ///
    /// # Errors
    /// As [`ConnectorModule::release`].
    pub async fn register(
        &self,
        ctx: &mut Context,
        registration: &Registration,
        r#use: ConnectorUse,
        signed: &Signed,
    ) -> Result<(), Refusal<ConnectorError>> {
        let one = [(registration.clone(), r#use)];
        self.release(ctx, &one, signed).await
    }

    /// Takes over every registration of one release in one transaction: all or none. What was
    /// in force stays where anything is refused.
    ///
    /// # Errors
    /// `WLT-1608` without two signatures over exactly these documents, `WLT-1611`, `1617`,
    /// `1614` or `1610` for a failed check of §15.2, `WLT-1613` for a change of use that §3.1
    /// does not draw, `WLT-1616` for a connector that is retired too early, and an unavailable
    /// database.
    pub async fn release(
        &self,
        ctx: &mut Context,
        connectors: &[(Registration, ConnectorUse)],
        signed: &Signed,
    ) -> Result<(), Refusal<ConnectorError>> {
        let trust = self.ports().signers();
        signed
            .proven(&*trust, self.0.clock.now())
            .map_err(|fault| refusal(fault.into()))?;
        let mut checked = Vec::new();
        for (registration, r#use) in connectors {
            let one = self.checked_document(signed, registration, *r#use).await;
            checked.push(one.map_err(refusal)?);
        }
        // Rows are locked in one order.
        checked.sort_by(|a, b| {
            a.registration
                .connector_id
                .cmp(&b.registration.connector_id)
        });
        let at = signed.signed_at();
        let boundary = Boundary::new("connector.Release", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.Register"), |tx| {
            let checked = &checked;
            Box::pin(async move { self.take_all(tx, checked, at).await })
        });
        done.await.map_err(|fault| match fault {
            Fault::Database(_) => ConnectorError::IllegalState.into(),
            other => refusal(other),
        })
    }

    async fn checked_document(
        &self,
        signed: &Signed,
        r: &Registration,
        r#use: ConnectorUse,
    ) -> Result<Checked, Fault> {
        let document = signed.document(r)?;
        let manifest = part(&document, "manifest");
        let simulator = manifest.get("simulator").and_then(Value::as_bool);
        let hosts: Vec<&str> = list(manifest, "addresses")
            .iter()
            .map(|a| text(a, "host"))
            .collect();
        let simulator = simulator != Some(false) || self.ports().simulated(&r.program, &hosts);
        // A connector that is on its way out is not held back by what it no longer meets.
        if matches!(r#use, ConnectorUse::Prepared | ConnectorUse::Active) {
            if simulator && self.ports().trust().env == proofs::Env::Live {
                return Err(ConnectorError::SimulatorInLive.into());
            }
            addresses(&document)?;
            let found = findings(&document, r, r#use, self.ports());
            if !found.is_empty() {
                return Err(invalid(&found));
            }
            let live = self.ports().trust().env == proofs::Env::Live;
            if live && r#use == ConnectorUse::Active && !self.supplier_named(&document) {
                return Err(invalid(&["supplier"]));
            }
        } else if text(&document, "use") != r#use.code() {
            return Err(invalid(&["document_differs"]));
        }
        if r#use == ConnectorUse::Active {
            self.described(r).await?;
            self.credentials_tested(r, manifest).await?;
        }
        Ok(Checked {
            registration: r.clone(),
            r#use,
            name: text(manifest, "name").to_owned(),
            simulator,
            behaviour: behaviour_hash(
                part(manifest, "settings_schema"),
                part(&document, "settings"),
            ),
        })
    }

    /// Asks program and gate now what they are; an old description is never used.
    async fn described(&self, r: &Registration) -> Result<(), Fault> {
        let program = self.ports().program(&r.connector_id);
        let program = program.filter(|p| p.identity() == r.program);
        let answer = match &program {
            Some(program) => tokio::time::timeout(CHECK_TIME, program.health())
                .await
                .ok()
                .flatten(),
            None => None,
        };
        let operations: BTreeSet<&str> = r.operations.iter().map(|o| o.name.as_str()).collect();
        let agrees = answer.is_some_and(|a| {
            let said = a.said;
            said.gate == r.gate
                && said.version == r.version
                && said.build_id == r.build_id
                && said.digest == r.digest
                && said
                    .operations
                    .iter()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>()
                    == operations
                && said.types.iter().collect::<BTreeSet<_>>()
                    == r.types.iter().collect::<BTreeSet<_>>()
        });
        agrees
            .then_some(())
            .ok_or_else(|| invalid(&["description"]))
    }

    /// The supplier is named, and its plan for leaving was tested on a day that has begun.
    fn supplier_named(&self, document: &Value) -> bool {
        let now = self.0.clock.now().to_string();
        let today = now.get(..10).map(kit_ids::CalendarDate::parse);
        today.is_some_and(|today| today.is_ok_and(|today| supplier_named(document, today)))
    }

    /// The gate reports every required credential as tested and valid for at least 7 d.
    async fn credentials_tested(&self, r: &Registration, manifest: &Value) -> Result<(), Fault> {
        let program = self.ports().program(&r.connector_id);
        let program = program.ok_or_else(|| invalid(&["credentials"]))?;
        let asked = program.credentials(r.connector_id.clone());
        let reports = tokio::time::timeout(CHECK_TIME, asked).await.ok().flatten();
        let reports = reports.unwrap_or_default();
        let least = self
            .0
            .clock
            .now()
            .unix_millis()
            .saturating_add(CREDENTIAL_LEFT_MS);
        let tested = |name: &str| {
            reports.iter().any(|c| {
                c.name == name
                    && c.state == ConnectorCredentialState::Current
                    && c.tested_at.is_some()
                    && c.expires_at.is_none_or(|at| at.unix_millis() >= least)
            })
        };
        let required = list(manifest, "credentials");
        let all = !required.is_empty() && required.iter().all(|c| tested(text(c, "name")));
        all.then_some(()).ok_or_else(|| invalid(&["credentials"]))
    }

    async fn take_all(&self, tx: &mut Tx<'_>, checked: &[Checked], at: i64) -> Result<(), Fault> {
        let before = tx.all::<ActiveTypes>(()).await?;
        for one in checked {
            self.take_over(tx, checked, one, at).await?;
        }
        // A type that the institution cannot do without keeps an active connector.
        let after = tx.all::<ActiveTypes>(()).await?;
        let lost = before
            .iter()
            .any(|kind| NEEDED.contains(&kind.0.as_str()) && !after.contains(kind));
        if lost {
            return Err(invalid(&["needed_type"]));
        }
        Ok(())
    }

    /// The report that an activation in `live` rests on. Its age counts only when the
    /// connector becomes active, or another build or setting does.
    async fn report_for(
        &self,
        tx: &mut Tx<'_>,
        one: &Checked,
        proven_before: bool,
    ) -> Result<Option<UuidText>, Fault> {
        if one.r#use != ConnectorUse::Active || self.ports().trust().env != proofs::Env::Live {
            return Ok(None);
        }
        let r = &one.registration;
        let build = hex(&r.build_id);
        let key = (
            r.version.as_str(),
            build.as_str(),
            one.behaviour.as_str(),
            one.name.as_str(),
            &r.types[..],
        );
        let found = tx.optional::<ProvingReport>(key).await?;
        let (id, report) = found.ok_or(ConnectorError::ReportMissing)?;
        let report: ConnectorReport = read_json(&report.ok_or(Fault::Damaged)?)?;
        let good = if proven_before {
            self.authentic_report(&report)
        } else {
            self.proven_report(&report)
        };
        if !good || report.result != crate::ConnectorReportResult::Passed {
            return Err(ConnectorError::ReportMissing.into());
        }
        parsed(&uuid(id)).map(Some)
    }

    async fn take_over(
        &self,
        tx: &mut Tx<'_>,
        checked: &[Checked],
        one: &Checked,
        at: i64,
    ) -> Result<(), Fault> {
        let r = &one.registration;
        let id = r.connector_id.as_str();
        let old = tx.optional::<InForce>((id,)).await?;
        let proof = format!("{} {} {}", r.version, hex(&r.build_id), one.behaviour);
        let was_active = old.as_ref().is_some_and(|o| o.0 == "active");
        let same = old.as_ref().is_some_and(|o| o.1 == proof);
        let report = self.report_for(tx, one, was_active && same).await?;
        self.store_registration(tx, one, report.as_ref(), at)
            .await?;
        let now = self.now();
        tx.run::<AddHealth>((id, now)).await?;
        if one.r#use == ConnectorUse::Retired {
            self.done_with(tx, id).await?;
        }
        let changed = tx.run::<SetUse>((id, one.r#use.code(), now)).await? > 0;
        if !changed || !matches!(one.r#use, ConnectorUse::Active | ConnectorUse::Retired) {
            return Ok(());
        }
        let mut event = ConnectorActivated {
            connector_id: parsed(id)?,
            types: r
                .types
                .iter()
                .map(|t| parsed(t))
                .collect::<Result<_, _>>()?,
            version: parsed(&r.version)?,
            report_id: report,
            replaced_connector_id: replaced(checked, r).map(|c| parsed(&c)).transpose()?,
        };
        let subject = uuid(self.new_row());
        if one.r#use == ConnectorUse::Active {
            return tell(tx, subject, &ConnectorEvent::Activated(event)).await;
        }
        event.replaced_connector_id = None;
        let retired = ConnectorRetired {
            connector_id: event.connector_id,
            types: event.types,
            version: event.version,
            report_id: event.report_id,
            replaced_connector_id: None,
        };
        tell(tx, subject, &ConnectorEvent::Retired(retired)).await
    }

    async fn store_registration(
        &self,
        tx: &mut Tx<'_>,
        one: &Checked,
        report: Option<&UuidText>,
        at: i64,
    ) -> Result<(), Fault> {
        let r = &one.registration;
        let operations: Vec<Value> = r.operations.iter().map(OperationSpec::json).collect();
        let operations = Value::from(operations).to_string();
        let rules = r.rules.json().to_string();
        let proof = json!({"env": self.ports().trust().env.write(),
            "simulator": one.simulator, "behaviour_hash": one.behaviour,
            "report_id": report.map(UuidText::as_str), "signed_at": at})
        .to_string();
        // Kept from the first registration on; this value is then not used.
        let path = self.random_path();
        let id = r.connector_id.as_str();
        tx.run::<PutRegistration>((
            id,
            &r.types,
            &r.document_id,
            &r.digest[..],
            &r.program,
            &r.gate,
            &r.version,
            &r.build_id[..],
            &rules,
            &path,
            &proof,
        ))
        .await?;
        tx.run::<DropOperations>((id,)).await?;
        tx.run::<PutOperations>((id, &operations)).await?;
        Ok(())
    }

    /// Refuses to retire while work is open or the connector drains too shortly.
    async fn done_with(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let minimum = self.ports().settings().drain_minimum;
        let since = self.now().earlier(minimum);
        let found = tx.optional::<OpenWork>((id, since)).await?;
        let Some((Some(calls), Some(callbacks), Some(files), early)) = found else {
            return Err(Fault::Damaged);
        };
        let count = |n: i32| u32::try_from(n).map_err(|_| Fault::Damaged);
        if calls != 0 || callbacks != 0 || files != 0 || early == Some(true) {
            let work = ConnectorError::OpenWork {
                calls: count(calls)?,
                callbacks: count(callbacks)?,
                files: count(files)?,
            };
            return Err(work.into());
        }
        Ok(())
    }
}
