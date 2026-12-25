// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads what was counted, inside the transaction that holds the head of the chain.

use std::collections::BTreeMap;

use proofs::{Currency, Exit, Instant, LedgerAccountId, Owner, Word as _};
use tokio_postgres::GenericClient;

use super::{Fault, hash, instant, maybe, millis, rows, unsigned};
use crate::decision::caps::{self, Bucket, Window};
use crate::decision::decide::Prepared;
use crate::decision::order::Order;
use crate::decision::settle::{Attempt, Books, Cover, Heard, UsedBefore};
use crate::home::day_of_begins;
use crate::policy::PolicyContent;
use crate::time::{DAY, before};

/// The books for this decision, and no more.
pub(crate) async fn load<C: GenericClient>(
    client: &C,
    prepared: &Prepared,
    policy: &PolicyContent,
    day_begins: u64,
    (last_at, now): (i64, Instant),
) -> Result<Books, Fault> {
    let (order, backed) = (&prepared.order, &prepared.backed);
    let part = backed.part(order);
    let party = order.party().map(proofs::Word::write);
    let owner = order.payer.write();
    let day = millis(day_of_begins(now, day_begins))?;
    let taken = "SELECT 1 FROM guard.permit WHERE (request_key = $1 OR instruction_id = $2) \
                 AND instruction_hash <> $3 LIMIT 1";
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] = [
        &order.request_key.as_str(),
        &order.id.write(),
        &order.hash.as_bytes().as_slice(),
    ];
    let allowance = "SELECT 1 FROM guard.allowance WHERE owner = $1 AND day = $2";
    let paid = "SELECT 1 FROM guard.permit WHERE result = 'granted' AND party = $1 \
                AND to_hash = $2 LIMIT 1";
    let to_hash = order.to_stored.as_bytes().as_slice();
    let paid_before = match &party {
        Some(party) => maybe(client, paid, &[party, &to_hash]).await?.is_some(),
        None => false,
    };
    let scopes = caps::scopes(order, backed, policy);
    let (tried, held_before) = movement(client, order).await?;
    Ok(Books {
        last: Some(instant(last_at)?),
        heard: heard(client).await?,
        taken: maybe(client, taken, &values).await?.is_some(),
        statements: statements(client, prepared).await?,
        attempts: attempts(client, &part).await?,
        uses: uses(client, prepared).await?,
        cover: cover(client, &order.from).await?,
        allowance_used: maybe(client, allowance, &[&owner, &day]).await?.is_some(),
        buckets: buckets(client, &scopes, before(now, 3 * DAY)).await?,
        paid_before,
        tried,
        held_before,
    })
}

type Movement = (BTreeMap<[u8; 32], String>, BTreeMap<String, u64>);

/// The connectors of the attempts of this movement, and what each of its parts has taken of a
/// hold.
async fn movement<C: GenericClient>(client: &C, order: &Order) -> Result<Movement, Fault> {
    let query = "SELECT instruction_hash, connector, part, held IS NOT NULL AND NOT EXISTS (\
                 SELECT 1 FROM guard.permit r WHERE r.replaces = p.n), amount + charges \
                 FROM guard.permit p WHERE p.from_account = $1 AND p.movement = $2 \
                 AND p.currency = $3 AND p.result = 'granted'";
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] = [
        &order.from.write(),
        &order.movement,
        &order.amount.currency().write(),
    ];
    let (mut tried, mut held) = (BTreeMap::new(), BTreeMap::new());
    for row in rows(client, query, &values).await? {
        if let Some(by) = row.try_get::<_, Option<String>>(1)? {
            tried.insert(*hash(row.try_get(0)?)?.as_bytes(), by);
        }
        if row.try_get(3)? {
            let taken = unsigned(row.try_get(4)?)?;
            let most: &mut u64 = held.entry(row.try_get(2)?).or_default();
            *most = (*most).max(taken);
        }
    }
    Ok((tried, held))
}

async fn heard<C: GenericClient>(client: &C) -> Result<Option<Heard>, Fault> {
    let row = maybe(client, "SELECT at, received FROM guard.watch", &[]).await?;
    row.map(|row| {
        Ok(Heard {
            at: instant(row.try_get(0)?)?,
            received: instant(row.try_get(1)?)?,
        })
    })
    .transpose()
}

async fn statements<C: GenericClient>(
    client: &C,
    prepared: &Prepared,
) -> Result<BTreeMap<(String, String), ([u8; 32], String)>, Fault> {
    let query = "SELECT hash, part FROM guard.statement_used WHERE issuer = $1 AND id = $2";
    let mut known = BTreeMap::new();
    for one in &prepared.statements {
        if let Some(row) = maybe(client, query, &[&one.issuer, &one.id]).await? {
            let seen = *hash(row.try_get(0)?)?.as_bytes();
            known.insert(
                (one.issuer.clone(), one.id.clone()),
                (seen, row.try_get(1)?),
            );
        }
    }
    Ok(known)
}

async fn attempts<C: GenericClient>(client: &C, part: &str) -> Result<Vec<Attempt>, Fault> {
    let query = "SELECT p.instruction_hash, p.permit_hash, p.posting, p.expires, p.amount, \
                 p.currency, p.charges, p.evidence, \
                 EXISTS (SELECT 1 FROM guard.permit r WHERE r.replaces = p.n) \
                 FROM guard.permit p WHERE p.part = $1 AND p.result = 'granted' ORDER BY p.n";
    let mut attempts = Vec::new();
    for row in rows(client, query, &[&part]).await? {
        let permit: Option<&[u8]> = row.try_get(1)?;
        let evidence: Option<&[u8]> = row.try_get(7)?;
        attempts.push(Attempt {
            instruction: hash(row.try_get(0)?)?,
            permit: permit.map(hash).transpose()?,
            posting: row.try_get(2)?,
            expires: instant(row.try_get(3)?)?,
            amount: unsigned(row.try_get(4)?)?,
            currency: row.try_get(5)?,
            charges: unsigned(row.try_get(6)?)?,
            evidence: evidence.map(hash).transpose()?,
            dead: row.try_get(8)?,
        });
    }
    Ok(attempts)
}

async fn uses<C: GenericClient>(
    client: &C,
    prepared: &Prepared,
) -> Result<BTreeMap<String, UsedBefore>, Fault> {
    let consent = "SELECT hash, used_amount, used_count FROM guard.consent WHERE reference = $1";
    let items = "SELECT item, part FROM guard.consent_item WHERE reference = $1 \
                 AND item = ANY($2)";
    let mut uses = BTreeMap::new();
    for one in &prepared.backed.uses {
        let Some(row) = maybe(client, consent, &[&one.reference]).await? else {
            continue;
        };
        let mut before = UsedBefore {
            hash: hash(row.try_get(0)?)?,
            amount: unsigned(row.try_get(1)?)?,
            count: u32::try_from(row.try_get::<_, i64>(2)?).map_err(|_| Fault)?,
            items: BTreeMap::new(),
        };
        for row in rows(client, items, &[&one.reference, &one.items]).await? {
            before.items.insert(row.try_get(0)?, row.try_get(1)?);
        }
        uses.insert(one.reference.clone(), before);
    }
    Ok(uses)
}

/// The cover of the account, less the permits that the watch has not counted yet.
async fn cover<C: GenericClient>(
    client: &C,
    account: &LedgerAccountId,
) -> Result<Option<Cover>, Fault> {
    let query = "SELECT c.owner, c.currency, c.available, c.batch, \
                 (SELECT coalesce(sum(p.amount + p.charges), 0)::bigint FROM guard.permit p \
                  WHERE p.from_account = c.account AND p.result = 'granted' \
                  AND p.n > c.permits_contained \
                  AND NOT EXISTS (SELECT 1 FROM guard.permit r WHERE r.replaces = p.n)) \
                 FROM guard.cover c WHERE c.account = $1";
    let Some(row) = maybe(client, query, &[&account.write()]).await? else {
        return Ok(None);
    };
    Ok(Some(Cover {
        account: account.clone(),
        owner: Owner::read(row.try_get(0)?).map_err(|_| Fault)?,
        currency: Currency::read(row.try_get(1)?).map_err(|_| Fault)?,
        available: unsigned(row.try_get(2)?)?,
        batch: unsigned(row.try_get(3)?)?,
        outstanding: unsigned(row.try_get(4)?)?,
    }))
}

pub(crate) const fn window_name(window: Window) -> &'static str {
    match window {
        Window::Minute => "minute",
        Window::Hour | Window::Rolling => "hour",
        Window::Day => "day",
    }
}

async fn buckets<C: GenericClient>(
    client: &C,
    scopes: &[String],
    since: Instant,
) -> Result<Vec<Bucket>, Fault> {
    let query = "SELECT scope, window_kind, start, currency, amount, count FROM guard.counter \
                 WHERE scope = ANY($1) AND window_kind = ANY($2) AND start >= $3";
    let windows = ["minute", "hour", "day"].to_vec();
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] =
        [&scopes, &windows, &millis(since)?];
    let mut buckets = Vec::new();
    for row in rows(client, query, &values).await? {
        let window = match row.try_get(1)? {
            "minute" => Window::Minute,
            "hour" => Window::Hour,
            "day" => Window::Day,
            _ => return Err(Fault),
        };
        buckets.push(Bucket {
            scope: row.try_get(0)?,
            window,
            start: instant(row.try_get(2)?)?,
            currency: Currency::read(row.try_get(3)?).map_err(|_| Fault)?,
            amount: unsigned(row.try_get(4)?)?,
            count: unsigned(row.try_get(5)?)?,
        });
    }
    Ok(buckets)
}

/// The exit that a stored word names.
pub(crate) fn posting(exit: Exit) -> bool {
    exit.write() == Exit::Wallet.write()
}
