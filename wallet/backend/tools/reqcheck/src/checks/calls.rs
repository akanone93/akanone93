// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-24: calls between modules follow the module map. RC-25: a named movement type,
//! connector operation, queue kind, role or key is defined in its place.

use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use super::table_of::{all, at, marks};
use crate::docs::table::{prose, ticked};
use crate::tree::{Tree, has_extension};

pub(super) fn check(tree: &Tree, found: &mut Vec<Finding>) {
    calls(tree, found);
    defined(tree, found);
}

/// The module map: module name to what it may call. `None` stands for every module.
fn map(tree: &Tree) -> BTreeMap<String, Option<String>> {
    let mut map = BTreeMap::new();
    for placed in all(tree, "module-map.md") {
        let table = &placed.table;
        let Some(may) = table.header.iter().position(|h| h == "May call") else {
            continue;
        };
        for (_, cells) in &table.rows {
            let first = at(cells, 0);
            let name = first
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or_default();
            let cell = at(cells, may);
            let every = cell.starts_with("every module");
            map.insert(name.to_owned(), (!every).then(|| cell.to_owned()));
        }
    }
    map
}

/// The names of the map that stand for a package or a module.
fn aliases(package: &str) -> &str {
    match package {
        "wallet" => "wallets",
        "pricing" => "pricing-limits",
        "party" => "parties",
        "connector" => "connectors",
        other => other,
    }
}

/// Settings come from `configuration` to every module; the map does not list it.
fn calls(tree: &Tree, found: &mut Vec<Finding>) {
    let map = map(tree);
    for placed in all(tree, "modules/") {
        let file = placed.file.rsplit('/').next().unwrap_or_default();
        let module = file.trim_end_matches(".md");
        let Some(Some(may)) = map.get(module) else {
            continue;
        };
        let allowed: BTreeSet<&str> = may
            .split(|c: char| !(c.is_ascii_lowercase() || c == '-'))
            .collect();
        for (line, cells) in &placed.table.rows {
            if at(cells, 0) != "Depends on" {
                continue;
            }
            for name in marks(at(cells, 1)) {
                let callee = aliases(&name);
                if map.contains_key(callee)
                    && callee != "configuration"
                    && !allowed.contains(callee)
                {
                    let reason = format!("the module map does not let {module} call it");
                    found.push(Finding::new("RC-24", &placed.file, *line, &name, &reason));
                }
            }
        }
    }
}

/// What the documents define in one place.
#[derive(Default)]
struct Places {
    keys: BTreeSet<String>,
    queues: BTreeSet<String>,
    types: BTreeSet<String>,
    operations: BTreeSet<String>,
}

fn places(tree: &Tree) -> Places {
    let mut places = Places::default();
    for placed in all(tree, "") {
        let (file, table) = (&placed.file, &placed.table);
        for (_, cells) in &table.rows {
            let first = at(cells, 0);
            if file.ends_with("/security.md") && table.starts(&["No.", "Key"]) {
                places.keys.insert(first.to_owned());
            }
            if file.ends_with("/operations.md") && table.starts(&["Kind", "Owner"]) {
                places.queues.extend(marks(first));
            }
            let listed = table.starts(&["Operation"]) || table.starts(&["Callback"]);
            if listed && file.ends_with("/connector-types.md") {
                let of = table.section.trim_matches('`');
                let ops = marks(first).into_iter().map(|o| format!("{of}.{o}"));
                places.operations.extend(ops);
            }
        }
        if file.ends_with("/connectors.md") && table.starts(&["Section", "Type"]) {
            let types = table.rows.iter().flat_map(|(_, c)| marks(at(c, 1)));
            places.types.extend(types);
        }
    }
    places
}

/// The keys `K-nn` of a line.
fn keys(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| {
            w.strip_prefix("K-")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn defined(tree: &Tree, found: &mut Vec<Finding>) {
    let places = places(tree);
    for (path, text) in &tree.files {
        if !path.starts_with("wallet/docs/") || !has_extension(path, "md") {
            continue;
        }
        for (number, line) in prose(text) {
            let mut add = |id: &str, reason: &str| {
                found.push(Finding::new("RC-25", path, number, id, reason));
            };
            if !places.keys.is_empty() {
                for key in keys(line).filter(|k| !places.keys.contains(*k)) {
                    add(key, "define the key in security §3.2");
                }
            }
            let parts: Vec<&str> = line.split('`').collect();
            for &[before, name] in parts.as_chunks::<2>().0 {
                let queue = before.ends_with("queue ") || before.ends_with("queue kind ");
                if queue && !places.queues.is_empty() && !places.queues.contains(name) {
                    add(name, "define the queue kind in operations §18");
                }
            }
            for name in ticked(line) {
                let operation = name.split_once('.').filter(|(of, op)| {
                    places.types.contains(*of) && op.starts_with(|c: char| c.is_ascii_uppercase())
                });
                if operation.is_some() && !places.operations.contains(name) {
                    add(name, "define the operation in the connector types");
                }
            }
        }
    }
}
