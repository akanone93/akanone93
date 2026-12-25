// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Leaving (MIG-081, MIG-082): the full export with its proof of completeness, and the
//! deletion after the confirmation, the retention and two persons.

use kit_contract::{Admitted, Code, UuidText};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::MigrationRunId;
use kit_money::{Instant, Money};
use serde_json::{Value, json};

use crate::common::{caller, row_of, uuid, uuid_text};
use crate::departure::ExportControl;
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    AddExport, ConfirmExport, Delivered, Erased, ExportExists, ExportRow, InsertRun, MayErase,
    WaitingExports,
};
use crate::sealing::{MANIFEST, seal};
use crate::secrets::sha256;
use crate::waves::two;
use crate::{
    ConfirmDeletionRequest, ConfirmDeletionResponse, MigrationError, Refusal,
    StartFullExportRequest, StartFullExportResponse, op,
};

const CAUSE: &str = "migration.Leave";
const NOT_ALLOWED: Fault = Fault::Own(MigrationError::DeletionNotAllowed);

/// The documented files of a full export: the objects of the templates, the journals of the
/// ledger and the audit trail.
pub const EXPORT_FILES: [&str; 23] = [
    "organisation",
    "person",
    "relation",
    "wallet",
    "opening_balance",
    "payee",
    "schedule",
    "saved_biller",
    "limit",
    "consent",
    "agent",
    "outlet",
    "float",
    "merchant",
    "shop",
    "code_translation",
    "card",
    "loan",
    "savings",
    "points",
    "history",
    "journal",
    "audit",
];

/// The export as the database holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRecord {
    /// `started`, `delivered`, `confirmed` or `deleted`.
    pub state: String,
    /// SHA-256 of the manifest that was delivered.
    pub manifest_hash: String,
    /// The certificate of the deletion; empty before it.
    pub certificate: String,
}

/// Records of a CSV text without its header; nothing for a text that was cut.
fn records(content: &str) -> Option<u64> {
    let (mut quoted, mut lines) = (false, 0_u64);
    for sign in content.chars() {
        match sign {
            '"' => quoted = !quoted,
            '\n' if !quoted => lines = lines.checked_add(1)?,
            _ => {}
        }
    }
    let whole = !quoted && content.ends_with('\n');
    lines.checked_sub(1).filter(|_| whole)
}

fn money(sums: &[Money]) -> Vec<(&str, i64)> {
    let mut all: Vec<(&str, i64)> = sums
        .iter()
        .map(|m| (m.currency().code(), m.minor_units()))
        .collect();
    all.sort_unstable();
    all
}

/// Every documented file has its control, once, and nothing else.
fn complete(controls: &[ExportControl]) -> bool {
    controls.len() == EXPORT_FILES.len()
        && EXPORT_FILES
            .iter()
            .all(|name| controls.iter().any(|c| c.name == *name))
}

/// What a new export is started with, or why not.
struct Start {
    id: RowId,
    run: RowId,
    by: String,
    days: i32,
    refused: Option<Fault>,
}

/// Writes the export and its run of use `leaving`, once; the kept answer of a repeat.
async fn begin(
    boundaries: &Boundaries,
    ctx: &mut Context,
    once: &Once,
    start: Start,
) -> Result<Option<StartFullExportResponse>, Fault> {
    let mut refused = start.refused;
    let (id, run, by, days) = (start.id, start.run, start.by, start.days);
    boundaries.step_boundary(Boundary::new(
        "migration.leaving",
        "begin",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
        let (once, by, refused) = (once.clone(), &by, refused.take());
        Box::pin(async move {
            if let Some(first) = once.answer(tx).await? {
                return Ok::<_, Fault>(Some(first));
            }
            if let Some(fault) = refused {
                return Err(fault);
            }
            if tx.optional::<ExportExists>((id,)).await? != Some((true,)) {
                let params = (run, "leaving", "live", "export", "", "", false, &**by, None);
                tx.run::<InsertRun>(params).await?;
                tx.run::<AddExport>((id, run, days)).await?;
            }
            Ok(None)
        })
    })
    .await
}

impl MigrationModule {
    /// The record of an export: what proves its completeness and its deletion.
    ///
    /// # Errors
    ///
    /// An error of the database.
    pub async fn export_record(
        &self,
        ctx: &mut Context,
        export: &str,
    ) -> Result<Option<ExportRecord>, Refusal<MigrationError>> {
        let Ok(export) = UuidText::parse(export) else {
            return Ok(None);
        };
        let id = uuid(&export).map_err(refusal)?;
        let found = self.export_row(ctx, id).await.map_err(refusal)?;
        Ok(
            found.map(|(state, _, manifest_hash, certificate)| ExportRecord {
                state,
                manifest_hash,
                certificate,
            }),
        )
    }

    async fn export_row(
        &self,
        ctx: &mut Context,
        id: RowId,
    ) -> Result<Option<(String, i64, String, String)>, Fault> {
        ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<ExportRow>((id,)).await?) })
        })
        .await
    }

    pub(crate) async fn start_export(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartFullExport>,
        request: StartFullExportRequest,
    ) -> Result<StartFullExportResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let key = admitted.key().ok_or(Fault::invalid("key"))?.to_string();
        let by = caller(admitted);
        let mark = self.keys.mark("export", &[by.as_bytes(), key.as_bytes()]);
        let id = RowId::new(*mark.first_chunk::<16>().ok_or(DAMAGED)?);
        let export_id = uuid_text(id)?;
        let valid = request.scope.as_str() == "all";
        let checked = two(admitted).and_then(|_| self.home(admitted));
        let ready =
            self.settings.export_recipient().is_some() && self.environments.of("live").is_some();
        let days = self.settings.export_deadline_days().clamp(10, 90);
        let days = i32::try_from(days).map_err(|_| DAMAGED)?;
        let allowed = checked.map(drop);
        let start = Start {
            id,
            run: row_of(MigrationRunId::new(&*self.clock, &*self.random)),
            by: caller(admitted),
            days,
            refused: match (valid, allowed, ready) {
                (false, ..) => Some(Fault::invalid("scope")),
                (_, Err(fault), _) => Some(fault),
                (.., false) => Some(Fault::General(GeneralError::FeatureDisabled)),
                _ => None,
            },
        };
        let first = begin(&self.boundaries, ctx, &once, start).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        self.deliver_export(ctx, id).await?;
        let answer = StartFullExportResponse { export_id };
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "start_export",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let (once, answer) = (once.clone(), answer.clone());
            Box::pin(async move {
                match once.answer(tx).await? {
                    Some(first) => Ok::<_, Fault>(first),
                    None => once.keep(tx, answer).await,
                }
            })
        })
        .await
    }

    /// Checks every file against its control, seals it and hands it over; the manifest goes
    /// last. Anything that is not whole stops the export (MIG-081).
    async fn deliver_export(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let row = self.export_row(ctx, id).await?;
        if row.ok_or(DAMAGED)?.0 != "started" {
            return Ok(());
        }
        let receiver = self.settings.export_recipient();
        let receiver = receiver.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let export = uuid_text(id)?;
        let export = export.as_str();
        let port = &self.ports.departure;
        let controls = port.export_controls(export).await;
        let mut controls = controls.map_err(|_| Fault::down())?;
        if !complete(&controls) {
            return Err(Fault::down());
        }
        controls.sort_by_key(|c| EXPORT_FILES.iter().position(|name| *name == c.name));
        let mut listed = Vec::new();
        for control in &controls {
            listed.push(self.deliver_file(&receiver, export, control).await?);
        }
        let files = Value::from(listed);
        let manifest = json!({"export": export, "files": files}).to_string();
        let sealed = seal(&receiver, export, MANIFEST, manifest.as_bytes());
        let handed = port
            .hand_over(export, MANIFEST, &sealed.ok_or(DAMAGED)?)
            .await;
        handed.map_err(|_| Fault::down())?;
        let (hash, files) = (sha256(manifest.as_bytes()), files.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "deliver_export",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let (hash, files) = (&hash, &files);
            Box::pin(async move {
                tx.run::<Delivered>((id, hash, files)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// One file, whole and with the sums of its owner, sealed and handed over; gives its
    /// line of the manifest.
    async fn deliver_file(
        &self,
        receiver: &[u8; 32],
        export: &str,
        control: &ExportControl,
    ) -> Result<Value, Fault> {
        let port = &self.ports.departure;
        let name = control.name.as_str();
        let file = port.export_file(export, name).await;
        let file = file.map_err(|_| Fault::down())?;
        if records(&file.content) != Some(control.records) {
            return Err(Fault::down());
        }
        if money(&control.sums) != money(&control.written) {
            return Err(Fault::Own(MigrationError::BalanceMismatch));
        }
        let content = file.content.as_bytes();
        let sealed = seal(receiver, export, name, content);
        let handed = port.hand_over(export, name, &sealed.ok_or(DAMAGED)?).await;
        handed.map_err(|_| Fault::down())?;
        let sums: Vec<Value> = money(&control.sums)
            .iter()
            .map(|(c, m)| json!({"currencyCode": c, "minorUnits": m.to_string()}))
            .collect();
        Ok(
            json!({"name": name, "records": control.records, "sums": sums,
            "sha256": sha256(content)}),
        )
    }

    pub(crate) async fn confirm(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmDeletion>,
        request: ConfirmDeletionRequest,
    ) -> Result<ConfirmDeletionResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let id = uuid(&request.export_id)?;
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "confirm 1",
            Moment::BeforeChange,
        ));
        let kept = ctx
            .transaction_boxed(Cause::operation(CAUSE), |tx| {
                let once = once.clone();
                Box::pin(async move { once.answer::<ConfirmDeletionResponse>(tx).await })
            })
            .await?;
        if let Some(first) = kept {
            return Ok(first);
        }
        let pair = two(admitted)?;
        self.home(admitted)?;
        let row = self.export_row(ctx, id).await?;
        let (state, delivered, ..) = row.ok_or(Fault::General(GeneralError::NotFound))?;
        match state.as_str() {
            "delivered" => self.confirmed(ctx, id, delivered, pair).await?,
            "confirmed" | "deleted" => {}
            _ => return Err(NOT_ALLOWED),
        }
        self.erase(ctx, id).await?;
        let state = Code::parse("deleted").map_err(|_| DAMAGED)?;
        let answer = ConfirmDeletionResponse { state };
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "confirm 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let (once, answer) = (once.clone(), answer.clone());
            Box::pin(async move {
                match once.answer(tx).await? {
                    Some(first) => Ok::<_, Fault>(first),
                    None => once.keep(tx, answer).await,
                }
            })
        })
        .await
    }

    /// Money that is open or moved after the export keeps the data.
    async fn at_rest(&self, delivered: i64) -> Result<(), Fault> {
        let since = Instant::from_unix_millis(delivered).map_err(|_| DAMAGED)?;
        match self.ports.departure.still_moving(since).await {
            Ok(false) => Ok(()),
            Ok(true) => Err(NOT_ALLOWED),
            Err(_) => Err(Fault::down()),
        }
    }

    async fn confirmed(
        &self,
        ctx: &mut Context,
        id: RowId,
        delivered: i64,
        (by, second): (String, String),
    ) -> Result<(), Fault> {
        let export = uuid_text(id)?;
        let port = &self.ports.departure;
        let letter = port.confirmation(export.as_str()).await;
        let letter = letter.map_err(|_| Fault::down())?.ok_or(NOT_ALLOWED)?;
        let ends = port.retention_ends().await;
        let ends = ends.map_err(|_| Fault::down())?.ok_or(NOT_ALLOWED)?;
        self.at_rest(delivered).await?;
        let ends = ends.unix_millis();
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "confirmed",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let (letter, by, second) = (&letter, &by, &second);
            Box::pin(async move {
                let done = tx
                    .optional::<ConfirmExport>((id, letter, by, second, ends))
                    .await?;
                if done.is_some() {
                    return Ok(());
                }
                // Another call for the same export may just have confirmed it.
                let row = tx.optional::<ExportRow>((id,)).await?;
                let confirmed = row.is_some_and(|row| row.0 == "confirmed" || row.0 == "deleted");
                confirmed.then_some(()).ok_or(NOT_ALLOWED)
            })
        })
        .await
    }

    /// Erases what was confirmed; the certificate is written with it.
    async fn erase(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let row = self.export_row(ctx, id).await?;
        let (state, delivered, ..) = row.ok_or(DAMAGED)?;
        if state != "confirmed" {
            return Ok(());
        }
        self.at_rest(delivered).await?;
        // A retention that was made longer since the confirmation holds the data.
        let ends = self.ports.departure.retention_ends().await;
        let ends = ends.map_err(|_| Fault::down())?.ok_or(NOT_ALLOWED)?;
        let ends = ends.unix_millis();
        let free = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<MayErase>((ends,)).await?) })
            })
            .await?;
        if free != Some((true,)) {
            return Err(NOT_ALLOWED);
        }
        let export = uuid_text(id)?;
        let erased = self.ports.departure.erase(export.as_str()).await;
        let erased = i64::try_from(erased.map_err(|_| Fault::down())?).map_err(|_| DAMAGED)?;
        self.boundaries.step_boundary(Boundary::new(
            "migration.leaving",
            "erase",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            Box::pin(async move {
                tx.run::<Erased>((id, erased)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Takes up exports and deletions that were left; gives the exports past their deadline.
    pub(crate) async fn leavings(&self, ctx: &mut Context) -> Result<Vec<String>, Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingExports>(()).await?) })
            })
            .await?;
        let mut overdue = Vec::new();
        for (id, state, late) in rows {
            let done = if state == "started" {
                self.deliver_export(ctx, id).await
            } else {
                self.erase(ctx, id).await
            };
            // What still waits is taken up by the next pass.
            if done.is_err() && state == "started" && late {
                overdue.push(uuid_text(id)?.as_str().to_owned());
            }
        }
        Ok(overdue)
    }
}
