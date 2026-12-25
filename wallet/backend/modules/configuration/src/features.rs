// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whether a feature is on (CFG-065, 071, 072, 075). Off unless switched on; what is unknown
//! is off.

use std::collections::BTreeSet;

use aws_lc_rs::digest::{SHA256, digest};

use crate::checks::Documents;
use crate::values::{Pack, Setting};

/// The share of customers that a person falls into, 0 to 9999, stable for a feature and party
/// (CFG-072).
#[must_use]
pub fn bucket(feature: &str, party: &str) -> u16 {
    let text = format!("{}:{feature}{party}", feature.len());
    let hash = digest(&SHA256, text.as_bytes());
    let first = hash
        .as_ref()
        .first_chunk::<8>()
        .copied()
        .unwrap_or([0xff; 8]);
    u16::try_from(u64::from_be_bytes(first) % 10_000).unwrap_or(u16::MAX)
}

/// Whether the documents switch a feature on: it and everything that it needs are on, no pack
/// value forbids one of them and no provider is missing (none is configured yet). A circle of
/// needs is off.
#[must_use]
pub fn on(feature: &str, documents: &Documents, pack: &Pack, day: &str) -> bool {
    let forbidden = match pack.on("services.forbidden", day).map(|v| &v.value) {
        Some(Setting::List(list)) => list.clone(),
        _ => BTreeSet::new(),
    };
    holds(feature, documents, &forbidden, &mut BTreeSet::new())
}

/// The needs of a feature that are not on, and the feature itself where a pack forbids it.
#[must_use]
pub fn missing(feature: &str, documents: &Documents, pack: &Pack, day: &str) -> Vec<String> {
    let found = documents
        .iter()
        .filter(|((kind, _), _)| kind == "features")
        .find_map(|(_, d)| d.get("features")?.get(feature));
    let needs = found.and_then(|f| f.get("requires")?.as_array());
    let mut missing: Vec<String> = needs
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter(|need| !on(need, documents, pack, day))
        .map(str::to_owned)
        .collect();
    if let Some(Setting::List(list)) = pack.on("services.forbidden", day).map(|v| &v.value)
        && list.contains(feature)
    {
        missing.push(feature.to_owned());
    }
    missing
}

fn holds<'a>(
    feature: &'a str,
    documents: &'a Documents,
    forbidden: &BTreeSet<String>,
    path: &mut BTreeSet<&'a str>,
) -> bool {
    let found = documents
        .iter()
        .filter(|((kind, _), _)| kind == "features")
        .find_map(|(_, d)| d.get("features")?.get(feature));
    let Some(found) = found else {
        return false;
    };
    let on = found.get("on").and_then(serde_json::Value::as_bool) == Some(true);
    if !on || forbidden.contains(feature) || !path.insert(feature) {
        return false;
    }
    let needs = found.get("requires").and_then(serde_json::Value::as_array);
    let all = needs.into_iter().flatten().all(|need| {
        need.as_str()
            .is_some_and(|n| holds(n, documents, forbidden, path))
    });
    path.remove(feature);
    all
}
