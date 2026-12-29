// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the operations share: the run, its view, events and pages.

use kit_contract::{Admitted, Declared, Token, UuidText, Wire};
use kit_db::{RowId, Rx, Tx};
use kit_errors::GeneralError;
use kit_ids::MigrationRunId;
use serde_json::Value;

use crate::fault::{DAMAGED, Fault};
use crate::once::read;
use crate::queries::{LockRun, Row, RunView};
use crate::secrets::{hex, uuid_row};
use crate::{MigrationError, MigrationEvent, MigrationRun};

/// A run under its lock.
pub(crate) struct Run {
    pub(crate) state: String,
    pub(crate) environment: String,
    pub(crate) prepared_by: String,
    pub(crate) updates: bool,
    pub(crate) generation: i32,
    pub(crate) paused: bool,
    pub(crate) attempts: i32,
    pub(crate) failure: String,
    pub(crate) report_hash: String,
    pub(crate) object_types: String,
    pub(crate) rolling_back: bool,
    /// Rollbacks of this environment before: what is made after one is made anew.
    pub(crate) epoch: i64,
}

impl Run {
    pub(crate) fn live(&self) -> bool {
        self.environment == "live"
    }

    /// Refuses a run that is in none of these states.
    pub(crate) fn require(&self, states: &[&str]) -> Result<(), Fault> {
        let fits = states.contains(&self.state.as_str());
        fits.then_some(())
            .ok_or(Fault::Own(MigrationError::RunState))
    }
}

/// Locks the run; every change of a run or of what belongs to it starts here.
pub(crate) async fn locked(tx: &mut Tx<'_>, run: RowId) -> Result<Run, Fault> {
    let rows: Vec<Row> = tx.lock::<LockRun>(&[run]).await?;
    let row = rows.into_iter().next();
    let row = row.ok_or(Fault::General(GeneralError::NotFound))?;
    Ok(Run {
        state: row.0,
        environment: row.1,
        prepared_by: row.2,
        updates: row.3,
        generation: row.4,
        paused: row.5,
        attempts: row.6,
        failure: row.7,
        report_hash: row.8,
        object_types: row.9,
        rolling_back: row.10,
        epoch: row.11,
    })
}

pub(crate) fn row_of(id: MigrationRunId) -> RowId {
    RowId::new(id.to_bytes())
}

pub(crate) fn run_id(row: RowId) -> Result<MigrationRunId, Fault> {
    MigrationRunId::from_bytes(*row.as_bytes()).map_err(|_| DAMAGED)
}

fn assemble(run: RowId, row: Option<(String, Option<RowId>)>) -> Result<MigrationRun, Fault> {
    let (text, trial_of) = row.ok_or(Fault::General(GeneralError::NotFound))?;
    let mut value: Value = serde_json::from_str(&text).map_err(|_| DAMAGED)?;
    let fields = value.as_object_mut().ok_or(DAMAGED)?;
    fields.insert("runId".into(), run_id(run)?.to_string().into());
    if let Some(trial) = trial_of {
        fields.insert("trialOf".into(), run_id(trial)?.to_string().into());
    }
    MigrationRun::accept(value).map_err(|_| DAMAGED)
}

pub(crate) async fn view(tx: &mut Tx<'_>, run: RowId) -> Result<MigrationRun, Fault> {
    let row = tx.optional::<RunView>((run,)).await?;
    assemble(run, row)
}

pub(crate) async fn read_view(rx: &mut Rx<'_>, run: RowId) -> Result<MigrationRun, Fault> {
    let row = rx.optional::<RunView>((run,)).await?;
    assemble(run, row)
}

/// Writes an event of a live run; a trial sends nothing (MIG-006).
pub(crate) async fn tell(
    tx: &mut Tx<'_>,
    run: &Run,
    id: MigrationRunId,
    event: MigrationEvent,
) -> Result<(), Fault> {
    if run.live() {
        kit_events::write(tx, id, &event).await?;
    }
    Ok(())
}

/// Who asks, as it is noted on runs, decisions and signatures.
pub(crate) fn caller<O: Declared>(admitted: &Admitted<O>) -> String {
    admitted.principal().name().clone()
}

pub(crate) fn uuid_text(row: RowId) -> Result<UuidText, Fault> {
    let h = hex(row.as_bytes());
    let part = |from, to| h.get(from..to).ok_or(DAMAGED);
    let text = format!(
        "{}-{}-{}-{}-{}",
        part(0, 8)?,
        part(8, 12)?,
        part(12, 16)?,
        part(16, 20)?,
        part(20, 32)?
    );
    UuidText::parse(&text).map_err(|_| DAMAGED)
}

pub(crate) fn uuid(text: &UuidText) -> Result<RowId, Fault> {
    uuid_row(text.as_str()).ok_or(Fault::invalid("matchId"))
}

/// Entries of one page.
pub(crate) fn page(size: Option<u32>) -> i64 {
    i64::from(size.unwrap_or(50).clamp(1, 200))
}

pub(crate) fn token(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| DAMAGED)
}

/// A value of an answer from its parts.
pub(crate) fn made<A: Wire>(value: &Value) -> Result<A, Fault> {
    read(&value.to_string())
}
