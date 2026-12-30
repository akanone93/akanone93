// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-23: page cards and operations agree.

use std::collections::BTreeSet;

use super::Finding;
use super::rights::Rights;
use super::table_of::{all, at, marks, operations};
use crate::tree::Tree;

const CHECK: &str = "RC-23";

pub(super) fn check(tree: &Tree, rights: &Rights, found: &mut Vec<Finding>) {
    let mut placed = BTreeSet::new();
    for (path, text) in &tree.files {
        if path.starts_with("wallet/docs/ui/pages/") {
            cards(path, text, rights, &mut placed, found);
        }
    }
    if placed.is_empty() {
        return;
    }
    for table in all(tree, "ui/") {
        if table.table.starts(&["Operations", "Used by"]) {
            for (_, cells) in &table.table.rows {
                placed.extend(operations(at(cells, 0)));
            }
        }
    }
    let people = ["staff", "business", "merchant", "partner"];
    for (name, (caller, _, file, line)) in &rights.calls {
        if people.iter().any(|p| caller.contains(p)) && !placed.contains(name) {
            let reason = "put the operation on a card or into the operations without a page";
            found.push(Finding::new(CHECK, file, *line, name, reason));
        }
    }
}

/// An operation of a module, written as `package.VerbObject`.
fn is_operation(name: &str) -> bool {
    name.split_once('.').is_some_and(|(package, verb)| {
        !package.is_empty()
            && package.bytes().all(|b| b.is_ascii_lowercase())
            && verb.starts_with(|c: char| c.is_ascii_uppercase())
            && verb.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn cards(
    path: &str,
    text: &str,
    rights: &Rights,
    placed: &mut BTreeSet<String>,
    found: &mut Vec<Finding>,
) {
    let mut card: Vec<String> = Vec::new();
    for (number, line) in (1..).zip(text.lines()) {
        if line.starts_with("### ") {
            card.clear();
        } else if line.starts_with("`/") {
            card = marks(line)
                .into_iter()
                .filter(|m| {
                    m.starts_with("wallet.") || m.starts_with("company.") || m.starts_with("shop.")
                })
                .collect();
        }
        let mut add = |id: &str, reason: &str| {
            found.push(Finding::new(CHECK, path, number, id, reason));
        };
        let names = marks(line);
        for (place, name) in names.iter().enumerate().filter(|(_, n)| is_operation(n)) {
            let Some((_, approval, ..)) = rights.calls.get(name) else {
                add(name, "name an operation that a module defines");
                continue;
            };
            placed.insert(name.clone());
            let after = names.get(place.saturating_add(1));
            if let Some(class) =
                after.filter(|c| ["S0", "S1", "S2", "S3", "S4"].contains(&c.as_str()))
                && line.contains(&format!("`{name}` (`{class}`"))
                && !(approval.contains("four-eyes") && approval.contains("permission"))
                && approval.contains("four-eyes") == ["S0", "S1"].contains(&class.as_str())
            {
                add(
                    name,
                    &format!("the class {class} is not the one of the module ({approval})"),
                );
            }
        }
        if line.starts_with("| Reads |") {
            reads(line, &card, rights, &mut add);
        }
    }
}

/// Every read without a right of its own is opened by a right of the page.
fn reads(line: &str, card: &[String], rights: &Rights, add: &mut dyn FnMut(&str, &str)) {
    if card.is_empty() {
        return;
    }
    for part in line.split(", ").filter(|p| !p.contains(" with `")) {
        for name in marks(part).iter().filter(|n| is_operation(n)) {
            let opened = card
                .iter()
                .any(|r| rights.opens.get(r).is_some_and(|ops| ops.contains(name)));
            // A read that no right of this kind opens needs none.
            let needed = card.iter().any(|r| {
                let staff = r.starts_with("wallet.");
                let mut same = rights
                    .opens
                    .iter()
                    .filter(|(k, _)| k.starts_with("wallet.") == staff);
                same.any(|(_, ops)| ops.contains(name))
            });
            if !opened && needed {
                add(name, "no right of the page opens what the page reads");
            }
        }
    }
}
