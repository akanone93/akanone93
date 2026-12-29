// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The alarms and the notices, as they are written and as the watch reads them.

use proofs::{Hash, Instant};
use tokio_postgres::GenericClient;
use tokio_postgres::types::ToSql;

use super::{Fault, instant, millis, rows, run, signed, unsigned};

/// A refusal or a fault that is a sign of a break-in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Alarm {
    /// Its number; a later one is higher.
    pub n: u64,
    /// The part of the cell that asked.
    pub part: String,
    /// The reason of the refusal, or the register that does not prove itself.
    pub reason: String,
    /// When.
    pub at: Instant,
}

/// `guard.destinationChanged`: what the owner of a destination must be told.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Notice {
    /// Its number; a later one is higher.
    pub n: u64,
    /// ID of the destination.
    pub destination: String,
    /// Whose account it is; not known where the end came before the entry.
    pub owner: Option<String>,
    /// The exit that it may be used with.
    pub exit: Option<String>,
    /// The last four characters of the account.
    pub last_four: Option<String>,
    /// `registered` or `ended`.
    pub state: String,
    /// When.
    pub at: Instant,
}

pub(crate) async fn raise<C: GenericClient>(
    client: &C,
    part: &str,
    reason: &str,
    at: Instant,
) -> Result<(), Fault> {
    let query = "SELECT guard.raise_alarm($1, $2, $3)";
    run(client, query, &[&part, &reason, &millis(at)?]).await?;
    Ok(())
}

/// Writes the notice within the transaction that changes the destination.
pub(crate) async fn tell<C: GenericClient>(
    client: &C,
    destination: &str,
    (owner, exit): (Option<String>, Option<String>),
    account: Option<(Hash, String)>,
    (state, at): (&str, Instant),
) -> Result<(), Fault> {
    let query = "SELECT guard.tell($1, $2, $3, $4, $5, $6, $7)";
    let (keyed, tail) = account.unzip();
    let keyed = keyed.map(|hash| hash.as_bytes().to_vec());
    let at = millis(at)?;
    let values: [&(dyn ToSql + Sync); 7] =
        [&destination, &owner, &exit, &state, &at, &keyed, &tail];
    run(client, query, &values).await?;
    Ok(())
}

/// The alarms after a number, at most so many.
pub(crate) async fn alarms<C: GenericClient>(
    client: &C,
    after: u64,
    most: u32,
) -> Result<Vec<Alarm>, Fault> {
    let query = "SELECT n, part, reason, at FROM guard.alarm WHERE n > $1 ORDER BY n LIMIT $2";
    let found = rows(client, query, &[&signed(after)?, &i64::from(most)]).await?;
    let read = found.into_iter().map(|row| {
        Ok(Alarm {
            n: unsigned(row.try_get(0)?)?,
            part: row.try_get(1)?,
            reason: row.try_get(2)?,
            at: instant(row.try_get(3)?)?,
        })
    });
    read.collect()
}

/// The notices after a number, at most so many.
pub(crate) async fn notices<C: GenericClient>(
    client: &C,
    after: u64,
    most: u32,
) -> Result<Vec<Notice>, Fault> {
    let query = "SELECT n, destination, owner, exit, state, at, last_four FROM guard.notice \
                 WHERE n > $1 ORDER BY n LIMIT $2";
    let found = rows(client, query, &[&signed(after)?, &i64::from(most)]).await?;
    let read = found.into_iter().map(|row| {
        Ok(Notice {
            n: unsigned(row.try_get(0)?)?,
            destination: row.try_get(1)?,
            owner: row.try_get(2)?,
            exit: row.try_get(3)?,
            state: row.try_get(4)?,
            at: instant(row.try_get(5)?)?,
            last_four: row.try_get(6)?,
        })
    });
    read.collect()
}
