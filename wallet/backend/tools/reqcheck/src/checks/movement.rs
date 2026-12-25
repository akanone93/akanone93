// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-18: one proof class for each movement type. RC-19: every sensitive action has a
//! class and, for a release, a test that refuses it with one signature less.

use std::collections::BTreeMap;

use super::Finding;
use super::table_of::{all, at, marks};
use crate::docs::{Documents, Kind};
use crate::tree::Tree;

const PROOFS: &str = "wallet/docs/contracts/proofs.md";

pub(super) fn check(tree: &Tree, docs: &Documents, strict: bool, found: &mut Vec<Finding>) {
    proof_classes(tree, found);
    sensitive(tree, docs, strict, found);
}

fn proof_classes(tree: &Tree, found: &mut Vec<Finding>) {
    let mut types = BTreeMap::new();
    let mut classed: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for placed in all(tree, "") {
        let (file, table) = (&placed.file, &placed.table);
        if file.ends_with("/movement.md") && table.starts(&["Type", "Flow"]) {
            for (line, cells) in &table.rows {
                for name in marks(at(cells, 0)) {
                    types.insert(name, (file.clone(), *line));
                }
            }
        }
        if file == PROOFS && table.starts(&["Movement types", "Class"]) {
            for (line, cells) in &table.rows {
                for name in marks(at(cells, 0)) {
                    let count = classed.entry(name).or_insert((*line, 0));
                    count.1 = count
                        .1
                        .saturating_add(usize::from(!at(cells, 1).is_empty()));
                }
            }
        }
    }
    if classed.is_empty() {
        return;
    }
    for (name, (file, line)) in &types {
        if classed.get(name).is_none_or(|c| c.1 != 1) {
            let reason = "give the type one proof class in one row of proofs §13.2";
            found.push(Finding::new("RC-18", file, *line, name, reason));
        }
    }
    for (name, (line, _)) in &classed {
        if !types.contains_key(name) {
            let reason = "name a movement type that movement §15 defines";
            found.push(Finding::new("RC-18", PROOFS, *line, name, reason));
        }
    }
}

fn sensitive(tree: &Tree, docs: &Documents, strict: bool, found: &mut Vec<Finding>) {
    for placed in all(tree, "modules/operations.md") {
        if !placed.table.starts(&["Action", "Operation", "Prepares"]) {
            continue;
        }
        for (line, cells) in &placed.table.rows {
            let action = at(cells, 0);
            let mut add = |id: &str, reason: &str| {
                found.push(Finding::new("RC-19", &placed.file, *line, id, reason));
            };
            let classes = marks(at(cells, 4));
            let known = |c: &String| ["S0", "S1", "S2", "S3", "S4"].contains(&c.as_str());
            if classes.is_empty() || !classes.iter().all(known) {
                add(action, "give the action a class S0 to S4");
            }
            for operation in marks(at(cells, 1)) {
                let defined = docs
                    .definitions
                    .iter()
                    .any(|d| d.kind == Kind::Operation && d.name == operation);
                if !defined {
                    add(&operation, "define the operation in its module");
                }
                let mark = format!("One signature less: {operation}.");
                if strict && !tree.files.values().any(|t| t.contains(&mark)) {
                    add(
                        &operation,
                        "add a test with the line `One signature less: <operation>.`",
                    );
                }
            }
        }
    }
}
