// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows of the registers against what the chain proves: none more, none fewer, none other.

use std::collections::BTreeMap;

use tokio_postgres::GenericClient;

use super::{Proven, StopRow, unproven};
use crate::refusal::GuardError;
use crate::store::{self, Fault, rows};

/// Compares the registers that are small enough to be read whole. Keys are compared when used.
pub(super) async fn compare<C: GenericClient>(
    client: &C,
    proven: &Proven,
) -> Result<(), GuardError> {
    staff(client, proven).await?;
    releases(client, proven).await?;
    policies(client, proven).await?;
    stops(client, proven).await
}

/// The first row in which the two differ.
fn same<V: PartialEq>(
    register: &'static str,
    held: &BTreeMap<String, V>,
    proven: &BTreeMap<String, V>,
) -> Result<(), GuardError> {
    let other = held
        .iter()
        .find(|(name, row)| proven.get(*name) != Some(row))
        .map(|(name, _)| name)
        .or_else(|| proven.keys().find(|name| !held.contains_key(*name)));
    match other {
        Some(name) => Err(unproven(register, name)),
        None => Ok(()),
    }
}

async fn staff<C: GenericClient>(client: &C, proven: &Proven) -> Result<(), GuardError> {
    let held = store::staff::load(client).await;
    let held = held.map_err(|Fault| unproven("staff_credential", "unreadable"))?;
    let keys = &proven.staff.credentials;
    for place in 0..held.credentials.len().max(keys.len()) {
        let (row, key) = (held.credentials.get(place), keys.get(place));
        if row != key {
            let who = row.or(key).map_or("", |one| one.staff.as_str());
            return Err(unproven("staff_credential", who));
        }
    }
    let rights = &proven.staff.assigned;
    for place in 0..held.assigned.len().max(rights.len()) {
        let (row, right) = (held.assigned.get(place), rights.get(place));
        if row != right {
            let who = row.or(right).map_or("", |one| one.staff.as_str());
            return Err(unproven("staff_assigned", who));
        }
    }
    if let Some(who) = held.gone.symmetric_difference(&proven.staff.gone).next() {
        return Err(unproven("staff_gone", who));
    }
    Ok(())
}

async fn releases<C: GenericClient>(client: &C, proven: &Proven) -> Result<(), GuardError> {
    let query = "SELECT digest, languages, ended FROM guard.release";
    let mut held = BTreeMap::new();
    for row in rows(client, query, &[]).await? {
        let digest: String = row.try_get(0).map_err(Fault::from)?;
        let languages: Vec<String> = row.try_get(1).map_err(Fault::from)?;
        let ended: bool = row.try_get(2).map_err(Fault::from)?;
        held.insert(digest, (languages, ended));
    }
    same("release", &held, &proven.releases)
}

async fn policies<C: GenericClient>(client: &C, proven: &Proven) -> Result<(), GuardError> {
    let query = "SELECT p.version, p.content, p.effective_at, p.loosens, o.version IS NOT NULL, \
                 p.digest = sha256(convert_to(p.content, 'UTF8')) FROM guard.policy p \
                 LEFT JOIN guard.policy_objection o USING (version)";
    let mut held = BTreeMap::new();
    for row in rows(client, query, &[]).await? {
        let version: i32 = row.try_get(0).map_err(Fault::from)?;
        let content: String = row.try_get(1).map_err(Fault::from)?;
        let effective: i64 = row.try_get(2).map_err(Fault::from)?;
        let loosens: bool = row.try_get(3).map_err(Fault::from)?;
        let objected: bool = row.try_get(4).map_err(Fault::from)?;
        let digest: bool = row.try_get(5).map_err(Fault::from)?;
        if !digest {
            return Err(unproven("policy", &version.to_string()));
        }
        held.insert(version.to_string(), (content, effective, loosens, objected));
    }
    let mut known = BTreeMap::new();
    for (version, one) in &proven.policies {
        let effective = store::millis(one.effective)?;
        let row = (one.content.clone(), effective, one.loosens, one.objected);
        known.insert(version.to_string(), row);
    }
    same("policy", &held, &known)
}

/// An order says itself what its row must hold.
async fn stops<C: GenericClient>(client: &C, proven: &Proven) -> Result<(), GuardError> {
    let query = "SELECT n, statement, scope, restriction, level, until FROM guard.stop";
    let mut held = BTreeMap::new();
    for row in rows(client, query, &[]).await? {
        let n: i64 = row.try_get(0).map_err(Fault::from)?;
        let statement: String = row.try_get(1).map_err(Fault::from)?;
        let scope: String = row.try_get(2).map_err(Fault::from)?;
        let restriction: String = row.try_get(3).map_err(Fault::from)?;
        let level: Option<String> = row.try_get(4).map_err(Fault::from)?;
        let until: Option<i64> = row.try_get(5).map_err(Fault::from)?;
        let row: StopRow = (statement, scope, restriction, level, until);
        held.insert(n.to_string(), row);
    }
    let known = proven
        .stops
        .iter()
        .map(|(n, row)| (n.to_string(), row.clone()));
    same("stop", &held, &known.collect())
}
