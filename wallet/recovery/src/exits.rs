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
    /// The references that nothing explains. While there is one, the exit cannot open.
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

/// Which departures a proven movement explains: the same receiver, amount and currency, and each
/// movement only one. The rest left without a proof.
pub(crate) async fn unproven<'a>(
    state: &Client,
    departures: &'a [Departure],
) -> Result<Vec<&'a Departure>, Fault> {
    let mut proven = proven(state).await?;
    let mut rest = Vec::new();
    for left in departures {
        let held = left.movement.as_ref().and_then(|id| proven.get(id));
        let fits = held.is_some_and(|(to, amount, currency)| {
            (to, *amount, currency) == (&left.to, left.amount, &left.currency)
        });
        match (&left.movement, fits) {
            (Some(id), true) => drop(proven.remove(id)),
            _ => rest.push(left),
        }
    }
    Ok(rest)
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
    let all = departures(outside, exit).await?;
    let rest = unproven(state, &all).await?;
    let unexplained: BTreeSet<&str> = rest.iter().map(|d| d.reference.as_str()).collect();
    let lines: Vec<String> = all
        .iter()
        .map(|d| {
            let how = if unexplained.contains(d.reference.as_str()) {
                "unexplained"
            } else {
                "proven"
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
