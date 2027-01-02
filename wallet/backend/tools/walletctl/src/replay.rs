// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell replay`, its report (recovery §4.1, §6): the movements that a preserved copy of the old
//! cell holds after the restored minute, each with its amount and whether a signed root covers
//! it. No name and no owner is told. Nothing is applied: that is the replay by proof of the
//! engine (`MOV-118`).

use std::path::Path;

use kit_db::install::{self, Statement};
use kit_ids::Instant;
use kit_program::config::{ConfigFault, Settings};
use ledger::LedgerProofResult;
use serde_json::{Value, json};

use crate::plan::{Plan, SHARED};
use crate::prove::{Signer, full};
use crate::{Fault, Proven, server};

const WORDS: &str = "wallet-cell-replay-report-v1";

const MOVEMENTS: &str = "SELECT format('%s %s %s %s', j.movement_id, l.currency, sum(l.amount), \
    CASE WHEN b.journal_id IS NULL THEN 'unsealed' ELSE 'sealed' END) \
    FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id \
    AND l.business_date = j.business_date AND l.side = 'debit' \
    LEFT JOIN ledger.block_journal AS b ON b.journal_id = j.id \
    AND b.business_date = j.business_date WHERE j.posted_at > $1::text::timestamptz \
    GROUP BY j.id, j.posted_at, j.movement_id, l.currency, b.journal_id \
    ORDER BY j.posted_at, j.id, l.currency";

impl Plan {
    /// The file of `cell replay`: the preserved copy and the restored minute.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn replay(file: &Path) -> Result<(Self, Instant), Fault> {
        let known: Vec<_> = SHARED.into_iter().chain(["replay.minute"]).collect();
        let settings = Settings::load(file, &known)?;
        let minute = Instant::parse(settings.text("replay.minute")?)
            .map_err(|_| ConfigFault::Invalid("replay.minute", "a moment in UTC"))?;
        Ok((Self::shared(&settings)?, minute))
    }
}

/// One line of the report; a movement is proven if the proof held and a root covers it.
fn movement(line: &str, proven: bool) -> Option<Value> {
    let mut words = line.split(' ');
    let (id, currency) = (words.next()?, words.next()?);
    let (amount, sealed) = (words.next()?, words.next()?);
    let state = if proven && sealed == "sealed" {
        "proven"
    } else {
        "unproven"
    };
    Some(json!({ "movementId": id, "currency": currency, "amount": amount, "proof": state }))
}

/// Writes the report. It succeeds if the proof of the copy held.
///
/// # Errors
/// A key that is missing, or a database that does not answer.
pub async fn replay(plan: &Plan, minute: Instant) -> Result<Proven, Fault> {
    let signer = Signer::read(&plan.keys.join("prove"));
    let signer = signer.ok_or(Fault::Keys("the key of the proof"))?;
    let (proof, _) = full(plan, None).await?;
    let proven = proof.result == LedgerProofResult::Succeeded;
    let config = server::config(plan, "wallet_owner", &plan.database);
    let since = minute.to_string();
    let asked = Statement {
        text: MOVEMENTS,
        values: &[&since],
    };
    let rows = install::listed(config, asked).await;
    let rows = rows.map_err(|_| Fault::Server("it does not list its movements"))?;
    let movements: Option<Vec<Value>> = rows.iter().map(|row| movement(row, proven)).collect();
    let movements = movements.ok_or(Fault::Proof("a movement cannot be read"))?;
    let result = json!({
        "cellId": plan.cell,
        "since": since,
        "ledgerOfTheCopy": if proven { "proven" } else { "notProven" },
        "applied": "0",
        "movements": movements,
    });
    Ok(Proven {
        succeeded: proven,
        signed: signer.line(WORDS, &result),
    })
}
