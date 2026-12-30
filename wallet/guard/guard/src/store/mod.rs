// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database of the guard: registers, counters, cover and permits. The rules that protect
//! money stand in the schema as well (`migrations`).

pub(crate) mod alarms;
pub(crate) mod books;
pub(crate) mod journal;
pub(crate) mod record;
pub(crate) mod registers;
pub(crate) mod staff;
pub(crate) mod watch;

use tokio_postgres::types::ToSql;
use tokio_postgres::{GenericClient, Row};

use proofs::{Hash, Instant};

/// The database could not be used, or holds what this program cannot read. It never ends in a
/// permit, and nothing of it is shown to a caller.
#[derive(Debug)]
pub(crate) struct Fault;

impl From<tokio_postgres::Error> for Fault {
    fn from(_: tokio_postgres::Error) -> Self {
        Self
    }
}

impl From<deadpool_postgres::PoolError> for Fault {
    fn from(_: deadpool_postgres::PoolError) -> Self {
        Self
    }
}

pub(crate) fn signed(value: u64) -> Result<i64, Fault> {
    i64::try_from(value).map_err(|_| Fault)
}

pub(crate) fn unsigned(value: i64) -> Result<u64, Fault> {
    u64::try_from(value).map_err(|_| Fault)
}

pub(crate) fn millis(at: Instant) -> Result<i64, Fault> {
    signed(at.as_millis())
}

pub(crate) fn instant(millis: i64) -> Result<Instant, Fault> {
    Instant::from_millis(unsigned(millis)?).map_err(|_| Fault)
}

pub(crate) fn hash(bytes: &[u8]) -> Result<Hash, Fault> {
    <[u8; 32]>::try_from(bytes)
        .map(Hash::from)
        .map_err(|_| Fault)
}

pub(crate) async fn rows<C: GenericClient>(
    client: &C,
    query: &str,
    values: &[&(dyn ToSql + Sync)],
) -> Result<Vec<Row>, Fault> {
    let statement = client.prepare(query).await?;
    Ok(client.query(&statement, values).await?)
}

pub(crate) async fn maybe<C: GenericClient>(
    client: &C,
    query: &str,
    values: &[&(dyn ToSql + Sync)],
) -> Result<Option<Row>, Fault> {
    Ok(rows(client, query, values).await?.into_iter().next())
}

pub(crate) async fn run<C: GenericClient>(
    client: &C,
    query: &str,
    values: &[&(dyn ToSql + Sync)],
) -> Result<u64, Fault> {
    let statement = client.prepare(query).await?;
    Ok(client.execute(&statement, values).await?)
}

/// Takes the head of the chain for this transaction and gives the time of the last permit.
pub(crate) async fn hold<C: GenericClient>(client: &C) -> Result<Instant, Fault> {
    let row = maybe(client, "SELECT * FROM guard.lock_head()", &[]).await?;
    instant(row.ok_or(Fault)?.try_get(0)?)
}
