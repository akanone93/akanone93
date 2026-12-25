// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that left without a proof (RCV-008): it is booked from the loss account `5400` to the
//! account through which it left. No wallet is lower because of it.

use std::collections::BTreeSet;

use proofs::Hash;
use tokio_postgres::Client;

use crate::exits::{departures, unproven};
use crate::ports::{Departure, Engine, Outside, Posting, Restored};
use crate::{Fault, db};

/// An ID that the same text gives in every run.
fn derived(what: &str, reference: &str) -> String {
    let hash = Hash::of(format!("recovery loss {what}\0{reference}").as_bytes());
    let mut id = String::new();
    for (at, byte) in hash.as_bytes().iter().take(16).enumerate() {
        if matches!(at, 4 | 6 | 8 | 10) {
            id.push('-');
        }
        // Version 8, variant 10: an ID that is made from a text.
        let byte = match at {
            6 => (byte & 0x0f) | 0x80,
            8 => (byte & 0x3f) | 0x80,
            _ => *byte,
        };
        for digit in [byte >> 4, byte & 0x0f] {
            id.extend(char::from_digit(digit.into(), 16));
        }
    }
    id
}

/// The loss as the engine gets it.
fn journal(reference: &str, loss: (&str, &str), amount: u64, currency: &str) -> Restored {
    let line = |account: &str, debit| Posting {
        account: account.to_owned(),
        debit,
        amount,
    };
    let key = derived("key", reference);
    Restored {
        key: format!("loss/{key}"),
        movement: derived("movement", reference),
        journal: derived("journal", reference),
        reference: format!("LOSS-{key}"),
        state: "completed".into(),
        kind: "loss".into(),
        party: String::new(),
        created_ms: 0,
        currency: currency.to_owned(),
        lines: vec![line(loss.0, true), line(loss.1, false)],
    }
}

/// The key under which the engine holds the loss of this reference.
pub(crate) fn key(reference: &str) -> String {
    format!("loss/{}", derived("key", reference))
}

/// Stores one loss. A statement that now says something else about it ends the run.
async fn note(
    state: &Client,
    reference: &str,
    (from, clearing): (&str, &str),
    amount: u64,
    currency: &str,
) -> Result<bool, Fault> {
    let amount = i64::try_from(amount).map_err(|_| Fault::Form)?;
    let insert = "INSERT INTO recovery.loss (reference, loss_account, clearing, amount, currency) \
                  VALUES ($1, $2::text::uuid, $3::text::uuid, $4, $5) ON CONFLICT DO NOTHING";
    state
        .execute(insert, &[&reference, &from, &clearing, &amount, &currency])
        .await
        .map_err(db)?;
    let query = "SELECT clearing::text = $2 AND amount = $3 AND currency = $4, applied \
                 FROM recovery.loss WHERE reference = $1";
    let row = state
        .query_one(query, &[&reference, &clearing, &amount, &currency])
        .await
        .map_err(db)?;
    if !row.get::<_, bool>(0) {
        return Err(Fault::Differs);
    }
    Ok(row.get(1))
}

/// Books everything that the outside systems show as gone and that no proven movement explains.
/// While a proven movement is not yet in the engine, nothing is booked: it could explain it.
pub(crate) async fn book(
    state: &Client,
    engine: &impl Engine,
    outside: &impl Outside,
    exits: &[String],
    accounts: &[(String, String)],
) -> Result<(), Fault> {
    let waiting =
        "SELECT 1 FROM recovery.movement WHERE decision = 'apply' AND NOT applied LIMIT 1";
    if state.query_opt(waiting, &[]).await.map_err(db)?.is_some() {
        return Ok(());
    }
    let mut all: Vec<(&str, Departure)> = Vec::new();
    for exit in exits {
        let stated = departures(outside, exit).await?;
        all.extend(stated.into_iter().map(|d| (exit.as_str(), d)));
    }
    // A movement that this build cannot judge may have its proof: nothing is booked for it, the
    // exit stays closed and staff decide.
    let sql = "SELECT id::text FROM recovery.movement WHERE reason = 'no_rule'";
    let rows = state.query(sql, &[]).await.map_err(db)?;
    let unjudged: BTreeSet<String> = rows.iter().map(|r| r.get(0)).collect();
    let mut batch = Vec::new();
    let mut references = BTreeSet::new();
    for (exit, left, amount) in unproven(state, &all).await? {
        if left
            .movement
            .as_ref()
            .is_some_and(|id| unjudged.contains(id))
        {
            continue;
        }
        let reference = format!("{exit}/{}", left.reference);
        let account = accounts.iter().find(|(c, _)| *c == left.currency);
        let (_, from) = account.ok_or(Fault::Differs)?;
        let pair = (from.as_str(), left.clearing.as_str());
        if !note(state, &reference, pair, amount, &left.currency).await? {
            batch.push(journal(&reference, pair, amount, &left.currency));
            references.insert((key(&reference), reference));
        }
    }
    send(state, engine, &batch, &references).await
}

/// Hands the losses to the engine and notes which it holds.
async fn send(
    state: &Client,
    engine: &impl Engine,
    batch: &[Restored],
    references: &BTreeSet<(String, String)>,
) -> Result<(), Fault> {
    if batch.is_empty() {
        return Ok(());
    }
    let held = engine.apply(batch).await?;
    if held.len() != batch.len() {
        return Err(Fault::Port);
    }
    let held: BTreeSet<&str> = batch
        .iter()
        .zip(held)
        .filter_map(|(m, held)| held.then_some(m.key.as_str()))
        .collect();
    let done: Vec<&str> = references
        .iter()
        .filter(|(key, _)| held.contains(key.as_str()))
        .map(|(_, reference)| reference.as_str())
        .collect();
    let sql = "UPDATE recovery.loss SET applied = true WHERE reference = ANY ($1)";
    state.execute(sql, &[&done]).await.map_err(db)?;
    Ok(())
}
