// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ARC-080`: a part of the edge holds no connection to a database and no crate that keeps
//! data. The parts are those of the zone "Edge" in the table of architecture.md §4.

use crate::checks::Finding;
use crate::tree::Tree;

const RULE: &str = "ARC-080";
const ARCHITECTURE: &str = "wallet/docs/architecture.md";
/// Crates that reach a database or keep something; those of the modules besides.
const KEEPING: [&str; 8] = [
    "kit_db",
    "kit_events",
    "kit_flow",
    "kit_jobs",
    "kit_sql",
    "postgres_protocol",
    "tokio_postgres",
    "kit_record",
];

fn edges(tree: &Tree) -> Vec<&str> {
    let text = tree.files.get(ARCHITECTURE).map_or("", String::as_str);
    let rows = text.lines().filter_map(|l| l.strip_prefix("| Edge | `"));
    rows.filter_map(|row| row.split_once('`').map(|(name, _)| name))
        .collect()
}

/// What breaks the rule. A part of the edge that is built needs the list of its crates.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<Finding> {
    let mut found = Vec::new();
    let edges = edges(tree);
    if edges.is_empty() {
        found.push(Finding::new(
            RULE,
            ARCHITECTURE,
            0,
            "Edge",
            "no part of the edge is named",
        ));
    }
    let modules: Vec<String> = tree
        .files
        .keys()
        .filter_map(|p| {
            p.strip_prefix("wallet/backend/modules/")?
                .strip_suffix("/Cargo.toml")
        })
        .map(|name| name.replace('-', "_"))
        .collect();
    for edge in edges {
        if !tree
            .files
            .contains_key(&format!("wallet/backend/parts/{edge}/Cargo.toml"))
        {
            continue;
        }
        let list = format!("wallet/registers/parts/{edge}.crates");
        let Some(crates) = tree.text(&list) else {
            found.push(Finding::new(
                RULE,
                &list,
                0,
                edge,
                "write the crates of this part",
            ));
            continue;
        };
        for name in crates.lines().filter(|l| !l.starts_with('#')) {
            if KEEPING.contains(&name) || modules.iter().any(|m| m == name) {
                found.push(Finding::new(RULE, &list, 0, name, "the edge keeps nothing"));
            }
        }
    }
    found
}
