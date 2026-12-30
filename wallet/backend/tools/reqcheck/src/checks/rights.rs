// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-21: every operation of staff, companies, shops and partners is opened by a right.
//! RC-22: the delivered roles hold defined rights that may meet in one person.

use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use super::table_of::{all, at, marks, operations};
use crate::docs::{Documents, Kind};
use crate::tree::Tree;

/// Operations with their callers, and what each permission or right opens.
pub(super) struct Rights {
    /// Operation to caller, approval, file and line.
    pub(super) calls: BTreeMap<String, (String, String, String, usize)>,
    /// Permission or right to the operations of its row.
    pub(super) opens: BTreeMap<String, BTreeSet<String>>,
}

impl Rights {
    pub(super) fn read(tree: &Tree) -> Self {
        let mut calls = BTreeMap::new();
        let mut opens: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for placed in all(tree, "modules/") {
            let table = &placed.table;
            if table.starts(&["Operation", "Caller"]) {
                for (line, cells) in &table.rows {
                    for name in operations(at(cells, 0)) {
                        let caller = at(cells, 1).to_owned();
                        let approval = at(cells, 3).to_owned();
                        calls.insert(name, (caller, approval, placed.file.clone(), *line));
                    }
                }
            }
            if table.starts(&["Permission", "Allows", "Operations"])
                || table.starts(&["Right", "Allows", "Operations"])
            {
                for (_, cells) in &table.rows {
                    for right in marks(at(cells, 0)) {
                        opens
                            .entry(right)
                            .or_default()
                            .extend(operations(at(cells, 2)));
                    }
                }
            }
        }
        Self { calls, opens }
    }

    fn opened(&self, operation: &str, staff: bool) -> bool {
        self.opens
            .iter()
            .filter(|(right, _)| right.starts_with("wallet.") == staff)
            .any(|(_, ops)| ops.contains(operation))
    }
}

pub(super) fn check(tree: &Tree, docs: &Documents, rights: &Rights, found: &mut Vec<Finding>) {
    for (name, (caller, _, file, line)) in &rights.calls {
        let mut add = |reason| found.push(Finding::new("RC-21", file, *line, name, reason));
        if caller.contains("staff") && !rights.opened(name, true) {
            add("name the operation in the row of a permission");
        }
        let company = ["business", "merchant", "partner"];
        if company.iter().any(|c| caller.contains(c)) && !rights.opened(name, false) {
            add("name the operation in a table Right | Allows | Operations");
        }
    }
    for d in &docs.definitions {
        if !matches!(d.kind, Kind::Permission | Kind::Right) {
            continue;
        }
        for name in rights.opens.get(&d.name).into_iter().flatten() {
            if !rights.calls.contains_key(name) {
                let reason = "the row names an operation that no module defines";
                found.push(Finding::new("RC-21", &d.file, d.line, name, reason));
            }
        }
    }
    roles(tree, docs, rights, found);
}

/// The permissions of "`ops`: search, view · `party`: view".
fn held(cell: &str) -> BTreeSet<String> {
    let mut held = BTreeSet::new();
    for group in cell.split('·') {
        let Some((package, actions)) = group.split_once(':') else {
            continue;
        };
        let Some(package) = marks(package).into_iter().next() else {
            continue;
        };
        for action in actions.split([',', ';']).map(str::trim) {
            let word = |c: char| c.is_ascii_lowercase() || c == '_' || c == '.';
            if !action.is_empty() && action.chars().all(word) {
                held.insert(format!("wallet.{package}.{action}"));
            }
        }
    }
    held
}

fn roles(tree: &Tree, docs: &Documents, rights: &Rights, found: &mut Vec<Finding>) {
    let mut roles: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut pairs = Vec::new();
    let mut actions = Vec::new();
    for placed in all(tree, "modules/operations.md") {
        let table = &placed.table;
        for (line, cells) in &table.rows {
            if table.starts(&["Role"]) {
                let cell = cells.last().map_or("", String::as_str);
                for role in marks(at(cells, 0)) {
                    let held = held(cell);
                    for right in &held {
                        let defined = docs
                            .definitions
                            .iter()
                            .any(|d| d.kind == Kind::Permission && d.name == *right);
                        if !defined {
                            let reason = format!("define the permission that {role} holds");
                            let f = Finding::new("RC-22", &placed.file, *line, right, &reason);
                            found.push(f);
                        }
                    }
                    roles.entry(role).or_default().extend(held);
                }
            } else if table.starts(&["First right", "Second right"]) {
                pairs.push((marks(at(cells, 0)), marks(at(cells, 1))));
            } else if table.starts(&["Action", "Operation", "Prepares"]) {
                actions.push((placed.file.clone(), *line, cells.clone()));
            }
        }
    }
    apart(&roles, &pairs, found);
    signable(&roles, rights, &actions, found);
}

type Pairs = [(Vec<String>, Vec<String>)];

fn apart(roles: &BTreeMap<String, BTreeSet<String>>, pairs: &Pairs, found: &mut Vec<Finding>) {
    for (role, held) in roles {
        for (first, second) in pairs {
            let a = first.iter().find(|r| held.contains(*r));
            let b = second.iter().find(|r| held.contains(*r));
            if let (Some(a), Some(b)) = (a, b) {
                let reason = format!("the role holds {a} and {b}, which never meet");
                let file = "wallet/docs/modules/operations.md";
                found.push(Finding::new("RC-22", file, 0, role, &reason));
            }
        }
    }
}

type Action = (String, usize, Vec<String>);

/// Each role that prepares or approves an action exists, and one of them holds its right.
fn signable(
    roles: &BTreeMap<String, BTreeSet<String>>,
    rights: &Rights,
    actions: &[Action],
    found: &mut Vec<Finding>,
) {
    for (file, line, cells) in actions {
        let people = [at(cells, 2), at(cells, 3)];
        let words = people.iter().flat_map(|c| c.split([' ', ',']));
        let named: Vec<&str> = words
            .filter(|w| w.contains('_') && !w.starts_with('`'))
            .collect();
        for role in named.iter().filter(|r| !roles.contains_key(**r)) {
            let reason = "name a delivered role of §14";
            found.push(Finding::new("RC-22", file, *line, role, reason));
        }
        let held: Vec<_> = named.iter().filter_map(|r| roles.get(*r)).collect();
        for operation in marks(at(cells, 1)) {
            let open: Vec<&String> = rights
                .opens
                .iter()
                .filter(|(r, ops)| r.starts_with("wallet.") && ops.contains(&operation))
                .map(|(r, _)| r)
                .collect();
            let can = held.iter().any(|h| open.iter().any(|r| h.contains(*r)));
            if !held.is_empty() && !open.is_empty() && !can {
                let reason = "no role that the action names holds a right that opens it";
                found.push(Finding::new("RC-22", file, *line, &operation, reason));
            }
        }
    }
}
