// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Step 9: the answer, the consents that are used and the counters, in one transaction.

use proofs::{Instant, Word as _};
use tokio_postgres::GenericClient;
use tokio_postgres::types::ToSql;

use super::books::{posting, window_name};
use super::{Fault, instant, maybe, millis, run, signed, unsigned};
use crate::decision::Backed;
use crate::decision::caps::Limit;
use crate::decision::decide::Permit;
use crate::decision::order::Order;
use crate::home::{UsedStatement, day_of_begins};
use crate::refusal::GuardError;

/// An answer as it stands in the database.
pub(crate) struct Stored {
    pub(crate) n: i64,
    pub(crate) result: String,
    pub(crate) again: Option<Instant>,
    pub(crate) id: Option<String>,
    pub(crate) statement: Option<String>,
    pub(crate) amount: u64,
    pub(crate) at: Instant,
    pub(crate) expires: Instant,
    pub(crate) relied: Vec<String>,
    pub(crate) keys: Vec<String>,
}

pub(crate) async fn stored<C: GenericClient>(
    client: &C,
    order: &Order,
) -> Result<Option<Stored>, Fault> {
    let query = "SELECT n, result, again, id, statement, amount, at, expires, relied, relied_keys \
                 FROM guard.permit WHERE instruction_hash = $1";
    let hash = order.hash.as_bytes().as_slice();
    let Some(row) = maybe(client, query, &[&hash]).await? else {
        return Ok(None);
    };
    let again: Option<i64> = row.try_get(2)?;
    Ok(Some(Stored {
        n: row.try_get(0)?,
        result: row.try_get(1)?,
        again: again.map(instant).transpose()?,
        id: row.try_get(3)?,
        statement: row.try_get(4)?,
        amount: unsigned(row.try_get(5)?)?,
        at: instant(row.try_get(6)?)?,
        expires: instant(row.try_get(7)?)?,
        relied: row.try_get(8)?,
        keys: row.try_get(9)?,
    }))
}

/// A permit that the decision has made, to be written.
pub(crate) struct Granted<'a> {
    pub(crate) permit: &'a Permit,
    pub(crate) id: &'a str,
    pub(crate) part: &'a str,
    /// What backed it. Its scopes and keys are kept: a stop or an end of one refuses the
    /// signature too.
    pub(crate) backed: &'a Backed,
    pub(crate) policy: u32,
}

/// What the decision has made, to be written.
pub(crate) enum Answer<'a> {
    Granted(Granted<'a>),
    Refused(GuardError),
}

/// Writes one answer. The database checks the single use, the caps and the cover once more.
pub(crate) async fn record<C: GenericClient>(
    client: &C,
    order: &Order,
    answer: Answer<'_>,
    now: Instant,
    day_begins: u64,
) -> Result<(), Fault> {
    let (granted, result, again) = match &answer {
        Answer::Granted(granted) => (Some(granted), "granted", None),
        Answer::Refused(error) => (None, error.reason(), error.again()),
    };
    let n = insert(client, order, granted, (result, again), (now, day_begins)).await?;
    if let Some(one) = granted {
        let repeated = one.backed.dead.is_some();
        consents(client, one.permit, one.part, (n, repeated)).await?;
        spend(client, &one.permit.statements, one.part).await?;
        counters(client, order, &one.permit.grant.limits, n).await?;
    }
    Ok(())
}

/// The row of the answer. Its number, its place in the chain and the cover are of the database.
async fn insert<C: GenericClient>(
    client: &C,
    order: &Order,
    granted: Option<&Granted<'_>>,
    (result, again): (&str, Option<Instant>),
    (now, day_begins): (Instant, u64),
) -> Result<i64, Fault> {
    let grant = granted.map(|one| &one.permit.grant);
    let query = "INSERT INTO guard.permit (id, instruction_hash, instruction_id, request_key, \
                 part, posting, party, owner, from_account, to_hash, connector, op, amount, \
                 charges, allowance, held, currency, result, again, cover_batch, \
                 policy_version, at, expires, day, evidence, movement, relied, relied_keys, \
                 replaces) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $27, $28, $29, \
                 (SELECT n FROM guard.permit WHERE instruction_hash = $26)) RETURNING n";
    let part = granted.map_or(order.movement.as_str(), |one| one.part);
    let values: [&(dyn ToSql + Sync); 29] = [
        &granted.map(|one| one.id),
        &order.hash.as_bytes().as_slice(),
        &order.id.write(),
        &order.request_key.as_str(),
        &part,
        &posting(order.exit),
        &order.party().map(proofs::Word::write),
        &order.payer.write(),
        &order.from.write(),
        &order.to_stored.as_bytes().as_slice(),
        &order.connector.as_ref().map(proofs::Text::as_str),
        &order.op.as_ref().map(proofs::Text::as_str),
        &signed(order.amount.minor_units())?,
        &signed(grant.map_or(0, |grant| grant.charges))?,
        &signed(grant.map_or(0, |grant| grant.allowance))?,
        &grant.and_then(|grant| grant.held).map(signed).transpose()?,
        &order.amount.currency().write(),
        &result,
        &again.map(millis).transpose()?,
        &grant.map(|grant| signed(grant.cover_batch)).transpose()?,
        &granted
            .map(|one| i32::try_from(one.policy))
            .transpose()
            .map_err(|_| Fault)?,
        &millis(now)?,
        &millis(order.not_after)?,
        &millis(day_of_begins(now, day_begins))?,
        &granted
            .and_then(|one| one.backed.evidence)
            .map(|hash| hash.as_bytes().to_vec()),
        &granted
            .and_then(|one| one.backed.dead.as_ref())
            .map(|dead| dead.0.as_bytes().to_vec()),
        &order.movement,
        &granted.map_or(&[][..], |one| &one.backed.relied),
        &granted.map_or(&[][..], |one| &one.backed.keys),
    ];
    let row = maybe(client, query, &values).await?.ok_or(Fault)?;
    Ok(row.try_get(0)?)
}

/// Each consent and each part of it once. An attempt in the place of a dead one, and the second
/// instruction of one movement, use the same part and add nothing.
async fn consents<C: GenericClient>(
    client: &C,
    permit: &Permit,
    part: &str,
    (n, repeated): (i64, bool),
) -> Result<(), Fault> {
    let known = "SELECT 1 FROM guard.consent_item WHERE reference = $1 AND item = ANY($2) \
                 AND part = $3";
    let consent = "INSERT INTO guard.consent AS c (reference, hash, most_amount, most_count, \
                   used_amount, used_count) VALUES ($1, $2, $3, $4, $5, 1) \
                   ON CONFLICT (reference) DO UPDATE SET \
                   used_amount = c.used_amount + excluded.used_amount, \
                   used_count = c.used_count + 1 WHERE c.hash = excluded.hash";
    let item = "INSERT INTO guard.consent_item (reference, item, part, n) VALUES ($1, $2, $3, $4)";
    for one in &permit.uses {
        let before = maybe(client, known, &[&one.reference, &one.items, &part]).await?;
        if before.is_some() && (repeated || !permit.grant.counts) {
            continue;
        }
        let values: [&(dyn ToSql + Sync); 5] = [
            &one.reference,
            &one.hash.as_bytes().as_slice(),
            &one.most_amount.map(signed).transpose()?,
            &one.most_count.map(i64::from),
            &signed(permit.amount_used)?,
        ];
        if run(client, consent, &values).await? != 1 {
            return Err(Fault);
        }
        for name in &one.items {
            run(client, item, &[&one.reference, name, &part, &n]).await?;
        }
    }
    Ok(())
}

/// A statement that confirms counts once: whether all of these were new, now entered for the part.
pub(crate) async fn spend<C: GenericClient>(
    client: &C,
    statements: &[UsedStatement],
    part: &str,
) -> Result<bool, Fault> {
    let query = "INSERT INTO guard.statement_used (issuer, id, hash, part) \
                 VALUES ($1, $2, $3, $4) ON CONFLICT (issuer, id) DO NOTHING";
    let mut fresh = true;
    for one in statements {
        let values: [&(dyn ToSql + Sync); 4] = [&one.issuer, &one.id, &one.hash.as_slice(), &part];
        fresh &= run(client, query, &values).await? == 1;
    }
    Ok(fresh)
}

/// In the order of scope and window, so that two writers never wait for each other in a circle.
async fn counters<C: GenericClient>(
    client: &C,
    order: &Order,
    limits: &[Limit],
    n: i64,
) -> Result<(), Fault> {
    let query = "INSERT INTO guard.counter AS c (scope, window_kind, currency, start, amount, \
                 count, most_amount, most_count, span, n) \
                 VALUES ($1, $2, $3, $4, $5, 1, $6, $7, $8, $9) \
                 ON CONFLICT (scope, window_kind, start, currency) DO UPDATE SET \
                 amount = c.amount + excluded.amount, count = c.count + 1, \
                 most_amount = excluded.most_amount, most_count = excluded.most_count, \
                 span = excluded.span, n = excluded.n";
    let mut limits: Vec<&Limit> = limits.iter().collect();
    limits.sort_by_key(|limit| (&limit.scope, window_name(limit.window)));
    for limit in limits {
        let values: [&(dyn ToSql + Sync); 9] = [
            &limit.scope,
            &window_name(limit.window),
            &order.amount.currency().write(),
            &millis(limit.start)?,
            &signed(order.amount.minor_units())?,
            &limit.most_amount.map(signed).transpose()?,
            &limit.most_count.map(signed).transpose()?,
            &signed(limit.span)?,
            &n,
        ];
        run(client, query, &values).await?;
    }
    Ok(())
}
