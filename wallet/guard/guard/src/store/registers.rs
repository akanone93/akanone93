// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads the rows of the keys and of the orders of the watch. Registers that are not stored
//! yet, company rules and labels, stay empty: what needs them is refused.

use std::collections::BTreeMap;

use proofs::{Instant, PersonKey, Restriction, Scope, ServiceLevel, Text, Word as _};
use tokio_postgres::GenericClient;

use super::{Fault, instant, maybe, millis, rows, unsigned};
use crate::decision::stops::{Held, Stops};
use crate::people::{KeyKind, KnownKeys, RegisteredKey};
use crate::request::PermitRequest;
use crate::time::after;

/// The keys that the confirmations name, and since when their persons and the payer are quiet.
pub(crate) async fn keys<C: GenericClient>(
    client: &C,
    request: &PermitRequest,
    payer: Option<String>,
    quiet_period: u64,
) -> Result<(KnownKeys, BTreeMap<String, Instant>), Fault> {
    let named: Vec<String> = request
        .evidence
        .iter()
        .flat_map(|evidence| evidence.confirmations())
        .filter_map(|confirmation| confirmation.key)
        .map(|key| key.write())
        .collect();
    let query = "SELECT thumbprint, party_id, kind, public_key, added_at, ended, waiting \
                 FROM guard.approval_key WHERE thumbprint = ANY($1)";
    let mut keys = KnownKeys::new();
    let mut parties: Vec<String> = payer.into_iter().collect();
    for row in rows(client, query, &[&named]).await? {
        let party: String = row.try_get(1)?;
        let kind = match row.try_get(2)? {
            "approval" => KeyKind::Approval,
            "phone" => KeyKind::Phone,
            _ => return Err(Fault),
        };
        let known = RegisteredKey {
            party: Text::read(&party)
                .ok()
                .and_then(|party| proofs::PartyId::read(party.as_str()).ok())
                .ok_or(Fault)?,
            kind,
            key: PersonKey::new(row.try_get(3)?).map_err(|_| Fault)?,
            added_at: instant(row.try_get(4)?)?,
            ended: row.try_get(5)?,
            waiting: row.try_get(6)?,
        };
        parties.push(party);
        keys.insert(row.try_get(0)?, known);
    }
    // Every new key begins a quiet period, also if nobody reports it, and also if it has ended
    // since.
    let query = "SELECT party_id, max(since) FROM (\
                 SELECT party_id, added_at AS since FROM guard.approval_key \
                 WHERE party_id = ANY($1) \
                 UNION ALL SELECT party_id, since FROM guard.quiet WHERE party_id = ANY($1)\
                 ) started GROUP BY party_id";
    let mut quiet = BTreeMap::new();
    for row in rows(client, query, &[&parties]).await? {
        let added = instant(row.try_get(1)?)?;
        quiet.insert(row.try_get(0)?, after(added, quiet_period));
    }
    Ok((keys, quiet))
}

/// The orders that act. A missing number, or an order that cannot be read, holds everything.
pub(crate) async fn stops<C: GenericClient>(client: &C, now: Instant) -> Result<Stops, Fault> {
    let query = "SELECT count(*), coalesce(max(n), 0) FROM guard.stop";
    let row = maybe(client, query, &[]).await?.ok_or(Fault)?;
    let mut gap = unsigned(row.try_get(0)?)? != unsigned(row.try_get(1)?)?;
    // The narrowest level since the last lift of the cell: no order widens it by itself.
    let query = "SELECT level FROM guard.stop WHERE level IS NOT NULL AND n >= (\
                 SELECT coalesce(max(n), 0) FROM guard.stop \
                 WHERE restriction = 'lift' AND scope = 'cell')";
    let mut level = ServiceLevel::Normal;
    for row in rows(client, query, &[]).await? {
        let named = ServiceLevel::read(row.try_get(0)?).map_err(|_| Fault)?;
        if level.is_wider_than(named) {
            level = named;
        }
    }
    let query = "SELECT scope, restriction, until FROM guard.stop s \
                 WHERE restriction <> 'lift' AND (until IS NULL OR until > $1) AND NOT EXISTS (\
                 SELECT FROM guard.stop l WHERE l.restriction = 'lift' AND l.scope = s.scope \
                 AND l.n > s.n)";
    let mut held = Vec::new();
    for row in rows(client, query, &[&millis(now)?]).await? {
        let scope = Scope::read(row.try_get(0)?);
        let restriction = Restriction::read(row.try_get(1)?);
        let until: Option<i64> = row.try_get(2)?;
        match (scope, restriction) {
            (Ok(scope), Ok(restriction)) => held.push(Held {
                scope,
                restriction,
                until: until.map(instant).transpose()?,
            }),
            _ => gap = true,
        }
    }
    Ok(Stops { level, gap, held })
}
