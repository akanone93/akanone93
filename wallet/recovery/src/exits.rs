// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every exit of the new cell stays closed until two different staff have signed its comparison
//! with the outside system (QLT-035).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use proofs::{Hash, StaffId, Word as _};
use tokio_postgres::Client;

use crate::ports::{Departure, Outside, Staff};
use crate::{Fault, db};

/// What staff see and sign: the comparison of one exit.
#[derive(Clone, PartialEq, Eq)]
pub struct ExitComparison {
    /// Its number.
    pub n: i64,
    /// What a signature is made over: the run, the exit and the hash of all lines.
    pub to_sign: Vec<u8>,
    /// One line for each thing that the outside system states, with what explains it.
    pub lines: Vec<String>,
    /// The references that neither a proof nor a booked loss explains. While there is one, the
    /// exit cannot open.
    pub unexplained: Vec<String>,
}

/// The proven movements that may have left, each with its receiver, amount and currency.
async fn proven(state: &Client) -> Result<BTreeMap<String, (String, u64, String)>, Fault> {
    let sql = "SELECT e.movement::text, e.receiver, e.amount, e.currency FROM recovery.exit_movement e \
               JOIN recovery.movement m ON m.id = e.movement WHERE m.applied";
    let rows = state.query(sql, &[]).await.map_err(db)?;
    rows.iter()
        .map(|r| {
            let amount = u64::try_from(r.get::<_, i64>(2)).map_err(|_| Fault::Form)?;
            Ok((r.get(0), (r.get(1), amount, r.get(3))))
        })
        .collect()
}

/// The proven movement that a departure names, if receiver and currency are its own.
fn fits<'a>(
    proven: &BTreeMap<String, (String, u64, String)>,
    left: &'a Departure,
) -> Option<(&'a str, u64)> {
    let id = left.movement.as_ref()?;
    let (to, amount, currency) = proven.get(id)?;
    (*to == left.to && *currency == left.currency).then_some((id.as_str(), *amount))
}

/// What of the departures no proven movement explains, with the amount. A proven movement
/// explains one departure, with the same receiver and currency, up to its amount; the claim is
/// stored, so that it holds across exits and runs.
pub(crate) async fn unproven<'a>(
    state: &Client,
    all: &'a [(&'a str, Departure)],
) -> Result<Vec<(&'a str, &'a Departure, u64)>, Fault> {
    let proven = proven(state).await?;
    let (mut movements, mut references) = (Vec::new(), Vec::new());
    for (exit, left) in all {
        if let Some((id, _)) = fits(&proven, left) {
            movements.push(id);
            references.push(format!("{exit}/{}", left.reference));
        }
    }
    let claim = "INSERT INTO recovery.claim SELECT m::uuid, r \
                 FROM unnest($1::text[], $2::text[]) AS t (m, r) ON CONFLICT DO NOTHING";
    state
        .execute(claim, &[&movements, &references])
        .await
        .map_err(db)?;
    let query = "SELECT movement::text, reference FROM recovery.claim WHERE reference = ANY ($1)";
    let claimed = state.query(query, &[&references]).await.map_err(db)?;
    let claimed: BTreeSet<(String, String)> =
        claimed.iter().map(|r| (r.get(0), r.get(1))).collect();
    let rest = all.iter().filter_map(|(exit, left)| {
        let reference = format!("{exit}/{}", left.reference);
        let held = |id: &str| claimed.contains(&(id.to_owned(), reference.clone()));
        let claim = fits(&proven, left).filter(|(id, _)| held(id));
        let explained = claim.map_or(0, |(_, amount)| amount);
        let open = left.amount.saturating_sub(explained);
        (open > 0).then_some((*exit, left, open))
    });
    Ok(rest.collect())
}

/// The losses that the engine holds, by `exit/reference`, with their amounts.
async fn booked(state: &Client) -> Result<BTreeMap<String, i64>, Fault> {
    let sql = "SELECT reference, amount FROM recovery.loss WHERE applied";
    let rows = state.query(sql, &[]).await.map_err(db)?;
    Ok(rows.iter().map(|r| (r.get(0), r.get(1))).collect())
}

/// What the outside system states, in one order, so that every run sees the same.
pub(crate) async fn departures(
    outside: &impl Outside,
    exit: &str,
) -> Result<Vec<Departure>, Fault> {
    let mut all = outside.departures(exit).await?;
    all.sort_by(|a, b| a.reference.cmp(&b.reference));
    // One reference twice is no statement.
    if all
        .windows(2)
        .any(|w| matches!(w, [a, b] if a.reference == b.reference))
    {
        return Err(Fault::Differs);
    }
    Ok(all)
}

/// Compares one exit with its outside system and stores the result.
///
/// # Errors
/// [`Fault::Database`] for an exit that was not entered, [`Fault::Port`] or [`Fault::Differs`]
/// for a statement that cannot be read as one.
pub async fn compare_exit(
    state: &Client,
    outside: &impl Outside,
    exit: &str,
) -> Result<ExitComparison, Fault> {
    let stated = departures(outside, exit).await?;
    let all: Vec<(&str, Departure)> = stated.into_iter().map(|d| (exit, d)).collect();
    let rest: BTreeMap<&str, u64> = unproven(state, &all)
        .await?
        .into_iter()
        .map(|(_, d, open)| (d.reference.as_str(), open))
        .collect();
    let losses = booked(state).await?;
    let mut unexplained = BTreeSet::new();
    let lines: Vec<String> = all
        .iter()
        .map(|(_, d)| {
            let lost = losses.get(&format!("{exit}/{}", d.reference));
            let lost = lost.and_then(|amount| u64::try_from(*amount).ok());
            let how = match rest.get(d.reference.as_str()) {
                None if lost.is_none() => "proven",
                Some(open) if lost == Some(*open) => "loss",
                _ => {
                    unexplained.insert(d.reference.as_str());
                    "unexplained"
                }
            };
            let (reference, amount, currency, to) = (&d.reference, d.amount, &d.currency, &d.to);
            format!("{reference:?} {amount} {currency:?} {to:?} {how}")
        })
        .collect();
    let run = "SELECT cell, new_cell, root FROM recovery.run";
    let run = state.query_one(run, &[]).await.map_err(db)?;
    let (cell, new_cell): (&str, &str) = (run.get(0), run.get(1));
    let root: i64 = run.get(2);
    let mut content = format!("recovery exit 1\n{cell}\n{new_cell}\n{root}\n{exit}\n");
    for line in &lines {
        writeln!(content, "{line}").map_err(|_| Fault::Form)?;
    }
    let hash = Hash::of(content.as_bytes());
    let count = i64::try_from(unexplained.len()).map_err(|_| Fault::Form)?;
    let insert = "INSERT INTO recovery.exit_comparison (exit, hash, unexplained) \
                  VALUES ($1, $2, $3) RETURNING n";
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] =
        [&exit, &hash.as_bytes().as_slice(), &count];
    let n: i64 = state.query_one(insert, &values).await.map_err(db)?.get(0);
    Ok(ExitComparison {
        n,
        to_sign: to_sign(exit, hash.as_bytes()),
        unexplained: unexplained.iter().map(|r| (*r).to_owned()).collect(),
        lines,
    })
}

fn to_sign(exit: &str, hash: &[u8]) -> Vec<u8> {
    [b"recovery exit signature 1\0", exit.as_bytes(), b"\0", hash].concat()
}

/// Takes the signature of one person over a comparison.
///
/// # Errors
/// [`Fault::Closed`] for a signature that is not theirs or not over this comparison, and for a
/// person or signature that is there already.
pub async fn sign_exit(
    state: &Client,
    staff: &impl Staff,
    n: i64,
    who: &str,
    signature: &[u8],
) -> Result<(), Fault> {
    let who = StaffId::read(who).map_err(|_| Fault::Closed)?.write();
    let sql = "SELECT exit, hash FROM recovery.exit_comparison WHERE n = $1";
    let row = state.query_opt(sql, &[&n]).await.map_err(db)?;
    let row = row.ok_or(Fault::Closed)?;
    let content = to_sign(row.get(0), row.get(1));
    if !staff.signed(&who, &content, signature)? {
        return Err(Fault::Closed);
    }
    let insert = "INSERT INTO recovery.exit_signature VALUES ($1, $2, $3)";
    let added = state.execute(insert, &[&n, &who, &signature]).await;
    added.map_err(|_| Fault::Closed)?;
    Ok(())
}

/// Opens an exit on its latest comparison.
///
/// # Errors
/// [`Fault::Closed`] unless the cell is open, all is explained and two different staff have
/// signed that comparison.
pub async fn open_exit(state: &Client, exit: &str) -> Result<(), Fault> {
    let sql = "INSERT INTO recovery.exit_open (exit, comparison) \
               SELECT $1, coalesce(max(n), 0) FROM recovery.exit_comparison WHERE exit = $1 \
               ON CONFLICT DO NOTHING";
    state
        .execute(sql, &[&exit])
        .await
        .map_err(|_| Fault::Closed)?;
    Ok(())
}

/// Whether money may leave by this exit. Unknown is closed.
pub async fn is_open(state: &Client, exit: &str) -> bool {
    let sql = "SELECT 1 FROM recovery.exit_open WHERE exit = $1";
    matches!(state.query_opt(sql, &[&exit]).await, Ok(Some(_)))
}
