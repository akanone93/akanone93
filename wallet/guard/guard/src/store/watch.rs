// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the watch writes, and the records that it reads.

use proofs::{Cover, Instant, Restrict, Word as _};
use tokio_postgres::GenericClient;
use tokio_postgres::types::ToSql;

use super::{Fault, hash, maybe, millis, rows, run, signed};
use crate::service::Record;

async fn heard<C: GenericClient>(client: &C, at: Instant, now: Instant) -> Result<(), Fault> {
    let query = "INSERT INTO guard.watch AS w (at, received) VALUES ($1, $2) \
                 ON CONFLICT (one) DO UPDATE SET at = excluded.at, received = excluded.received \
                 WHERE excluded.at > w.at";
    run(client, query, &[&millis(at)?, &millis(now)?]).await?;
    Ok(())
}

/// Takes what is newer of a cover statement. The caller holds the head of the chain.
pub(crate) async fn put_cover<C: GenericClient>(
    client: &C,
    cover: &Cover,
    (at, now): (Instant, Instant),
) -> Result<(), Fault> {
    let query = "INSERT INTO guard.cover AS c (account, owner, currency, available, batch, \
                 permits_contained) VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (account) DO UPDATE SET owner = excluded.owner, \
                 currency = excluded.currency, available = excluded.available, \
                 batch = excluded.batch, permits_contained = excluded.permits_contained \
                 WHERE excluded.batch > c.batch \
                 AND excluded.permits_contained >= c.permits_contained";
    for one in &cover.accounts {
        let values: [&(dyn ToSql + Sync); 6] = [
            &one.account.write(),
            &one.owner.write(),
            &one.currency.write(),
            &signed(one.available.minor_units())?,
            &signed(cover.n)?,
            &signed(cover.permits)?,
        ];
        run(client, query, &values).await?;
    }
    heard(client, at, now).await
}

/// Enters an order that holds something back. The same number is entered once.
pub(crate) async fn put_stop<C: GenericClient>(
    client: &C,
    (n, until, statement): (u64, Option<Instant>, &str),
    order: &Restrict,
    (at, now): (Instant, Instant),
) -> Result<(), Fault> {
    let query = "INSERT INTO guard.stop (n, statement, scope, restriction, level, until) \
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (n) DO NOTHING";
    let values: [&(dyn ToSql + Sync); 6] = [
        &signed(n)?,
        &statement,
        &order.scope.write(),
        &order.restriction.write(),
        &order.level.as_ref().map(proofs::Word::write),
        &until.map(millis).transpose()?,
    ];
    if run(client, query, &values).await? == 0 {
        let same = "SELECT 1 FROM guard.stop WHERE n = $1 AND statement = $2";
        // One number with two orders: the sender is not to be believed.
        maybe(client, same, &[&signed(n)?, &statement])
            .await?
            .ok_or(Fault)?;
    }
    heard(client, at, now).await
}

/// The records after a number, in their order.
pub(crate) async fn records<C: GenericClient>(
    client: &C,
    after: u64,
    most: u32,
) -> Result<Vec<Record>, Fault> {
    let query = "SELECT n, instruction_hash, result, prev, hash FROM guard.permit \
                 WHERE n > $1 ORDER BY n LIMIT $2";
    let found = rows(client, query, &[&signed(after)?, &i64::from(most)]).await?;
    found
        .into_iter()
        .map(|row| {
            Ok(Record {
                n: super::unsigned(row.try_get(0)?)?,
                instruction: hash(row.try_get(1)?)?,
                result: row.try_get(2)?,
                prev: hash(row.try_get(3)?)?,
                hash: hash(row.try_get(4)?)?,
            })
        })
        .collect()
}
