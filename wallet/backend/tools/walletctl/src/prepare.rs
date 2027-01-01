// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell prepare`: every night an empty cell is built from the signed release, tested and thrown
//! away, so that nobody finds out in an emergency what no longer works (recovery §4, `RCV-013`).
//! It never touches a cell with a customer: the name of its database says what it is, and a
//! database with an account of somebody is refused.

use std::path::PathBuf;
use std::time::Duration;

use kit_ids::{BusinessDate, Clock as _, SystemClock};
use serde_json::{Value, json};

use crate::create::{build, migrations, opened, working};
use crate::plan::Plan;
use crate::prove::{Signer, full, present};
use crate::{Fault, server, set};

/// What the signature of this kind of result begins with.
const WORDS: &str = "wallet-cell-prepared-v1";
/// The end of the name of a database that may be thrown away.
const ENDING: &str = "_prepared";
/// The longest time of the proof over the empty ledger.
const PROOF: Duration = Duration::from_secs(600);

/// The result of one night.
#[derive(Clone, Debug)]
pub struct Prepared {
    /// Whether every check held.
    pub succeeded: bool,
    /// The result with its signature, one line of JSON.
    pub signed: String,
}

/// Milliseconds since the start of a step; the next step starts now.
fn lap(since: &mut i64) -> i64 {
    let now = SystemClock.now().unix_millis();
    let passed = now.saturating_sub(*since).max(0);
    *since = now;
    passed
}

/// The own folder of this procedure for keys, which ends with the cell.
fn keys(plan: &Plan) -> PathBuf {
    plan.keys.join(&plan.database)
}

/// Removes the keys of the cell that is thrown away; nothing if there are none.
fn forget(plan: &Plan) -> Result<(), Fault> {
    match std::fs::remove_dir_all(keys(plan)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(Fault::Keys("the keys of the prepared cell stay"))
        }
        _ => Ok(()),
    }
}

/// Every check of the new cell with its answer, in the order in which they are told.
async fn checks(cell: &Plan, again: bool) -> Result<Vec<(&'static str, bool)>, Fault> {
    let owner = opened(cell, "wallet_owner", PROOF)?;
    let more = working(&owner, PROOF)?.migrate(&migrations()).await?;
    let parts = server::parts(cell).await?;
    let today: String = SystemClock.now().to_string().chars().take(10).collect();
    let today = BusinessDate::parse(&today).map_err(|_| Fault::Proof("the day"))?;
    let (proof, _) = full(cell, Some(today)).await?;
    Ok(vec![
        ("finished", server::is_finished(cell).await?),
        ("secondIsRefused", again),
        ("nothingToMigrate", more == 0),
        ("everyPartSignsIn", parts),
        (
            "ledgerProven",
            proof.result == ledger::LedgerProofResult::Succeeded,
        ),
        ("holdsNobody", server::is_empty(cell).await),
    ])
}

/// Builds the cell of the plan in a database of its own, tests it and throws it away. What an
/// earlier call has left is thrown away first.
///
/// # Errors
/// A plan whose database may not be thrown away, and the first step that does not hold; then
/// the unfinished cell stays for the person who looks for the reason, until the next call.
pub async fn prepare(plan: &Plan) -> Result<Prepared, Fault> {
    let new = plan.new.as_ref().ok_or(Fault::Usage)?;
    if !plan.database.ends_with(ENDING) {
        return Err(Fault::Server("the name must end with _prepared"));
    }
    let signer = Signer::read(&plan.keys.join("prove"));
    let signer = signer.ok_or(Fault::Keys("the key of the proof"))?;
    let release = set::read(new)?;
    let cell = Plan {
        keys: keys(plan),
        ..plan.clone()
    };
    let started = SystemClock.now();
    let (made, checked, built, tested) = server::passing(&cell, new, async || {
        forget(plan)?;
        let mut since = started.unix_millis();
        let made = build(&cell, new, &release).await?;
        let built = lap(&mut since);
        let again = build(&cell, new, &release).await;
        let checked = checks(&cell, matches!(again, Err(Fault::Exists))).await?;
        Ok((made, checked, built, lap(&mut since)))
    })
    .await?;
    forget(plan)?;
    let succeeded = checked.iter().all(|(_, holds)| *holds);
    let named = checked
        .iter()
        .map(|(name, holds)| ((*name).to_owned(), Value::Bool(*holds)));
    let result = present(json!({
        "cellId": plan.cell,
        "database": plan.database,
        "migrations": made.migrations,
        "checks": named.collect::<serde_json::Map<_, _>>(),
        "builtInMs": built.to_string(),
        "checkedInMs": tested.to_string(),
        "result": if succeeded { "succeeded" } else { "failed" },
        "startedAt": started.to_string(),
        "finishedAt": SystemClock.now().to_string(),
    }));
    Ok(Prepared {
        succeeded,
        signed: signer.line(WORDS, &result),
    })
}
