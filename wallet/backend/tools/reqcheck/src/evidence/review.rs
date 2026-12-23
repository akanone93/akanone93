// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Review records under `wallet/test/reviews/`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Unreadable;
use crate::tree::Tree;

const REVIEWS: &str = "wallet/test/reviews/";

/// The requirement IDs of the records that are accepted.
///
/// A record is accepted if it names commit and session, every finding is `closed`, and the
/// note of its step lists authors among whom the reviewing session is not.
pub(super) fn accepted(tree: &Tree) -> Result<BTreeSet<String>, Unreadable> {
    let mut ids = BTreeSet::new();
    for (path, text) in &tree.files {
        let Some(name) = path.strip_prefix(REVIEWS) else {
            continue;
        };
        let Some(step) = name.strip_suffix(".json") else {
            continue;
        };
        let record: Value = serde_json::from_str(text).map_err(|_| Unreadable(path.clone()))?;
        let text_of = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or_default();
        let session = text_of("session").trim();
        let closed = record
            .get("findings")
            .and_then(Value::as_array)
            .is_some_and(|all| {
                all.iter()
                    .all(|f| f.get("state").and_then(Value::as_str) == Some("closed"))
            });
        if session.is_empty() || text_of("commit").is_empty() || !closed {
            continue;
        }
        if !separate(tree, step, session) {
            continue;
        }
        let named = record.get("requirements").and_then(Value::as_array);
        for id in named.into_iter().flatten().filter_map(Value::as_str) {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids)
}

fn separate(tree: &Tree, step: &str, session: &str) -> bool {
    let note = tree.files.get(&format!("wallet/notes/{step}.md"));
    note.and_then(|note| {
        note.lines()
            .find_map(|l| l.strip_prefix("| Author sessions |"))
    })
    .is_some_and(|authors| !authors.contains(session))
}
