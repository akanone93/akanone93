// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `CFG-113`: every key of a country pack and every setting has a reader in a program and a
//! test that names it. What still lacks one stands in a list that has to be exact: a new key
//! without a reader fails, and so does an entry that got one.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::checks::Finding;
use crate::tree::{Tree, has_extension};

const RULE: &str = "CFG-113";
const PACK: &str = "wallet/backend/modules/configuration/src/keys.rs";
const SETTINGS: &str = "wallet/registers/settings/";
/// Keys that no program reads.
pub const IDLE: &str = "wallet/registers/readers/idle.txt";
/// Keys with a reader that no test names.
pub const UNPROVEN: &str = "wallet/registers/readers/unproven.txt";

fn literals(text: &str, into: &mut BTreeSet<String>) {
    let words = text.split('"').map(str::trim);
    into.extend(words.filter(|w| w.contains('.')).map(str::to_owned));
}

/// Every key that a value can be stated for.
fn keys(tree: &Tree) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let pack = tree.files.get(PACK).map_or("", String::as_str);
    for rest in pack.split("key(\"").skip(1) {
        found.extend(rest.split_once('"').map(|(key, _)| key.to_owned()));
    }
    let registers = tree
        .files
        .iter()
        .filter(|(path, _)| path.starts_with(SETTINGS) && has_extension(path, "json"));
    for (_, text) in registers {
        let file: Value = serde_json::from_str(text).unwrap_or_default();
        let rows = file.get("settings").and_then(Value::as_array);
        for row in rows.into_iter().flatten() {
            let names = row.get("keys").and_then(Value::as_array);
            let names = names.into_iter().flatten().filter_map(Value::as_str);
            found.extend(names.map(str::to_owned));
        }
    }
    found
}

/// A key with a gap, such as `levels.<n>.name`, is named by the text before the gap.
fn names(literals: &BTreeSet<String>, key: &str) -> bool {
    match key.split_once('<') {
        None => literals.contains(key),
        Some((head, _)) => literals.iter().any(|l| l.starts_with(head)),
    }
}

fn listed(tree: &Tree, path: &str) -> BTreeSet<String> {
    let stored = tree.text(path).unwrap_or_default();
    let text = tree.files.get(path).unwrap_or(&stored);
    let lines = text.lines().filter(|l| !l.starts_with('#'));
    lines.filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// The two lists as they should be.
#[must_use]
pub fn lists(tree: &Tree) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut read, mut proven) = (BTreeSet::new(), BTreeSet::new());
    for (path, text) in &tree.files {
        let own = path.starts_with("wallet/backend/") && has_extension(path, "rs");
        // The module of the configuration carries the keys and is no reader of them.
        if !own || path.contains("/modules/configuration/") || path.contains("/src/interface/") {
            continue;
        }
        if path.contains("/tests/") {
            literals(text, &mut proven);
            continue;
        }
        let (product, tests) = text.split_once("#[cfg(test)]").unwrap_or((text, ""));
        literals(product, &mut read);
        literals(tests, &mut proven);
    }
    let (with, idle): (BTreeSet<_>, BTreeSet<_>) =
        keys(tree).into_iter().partition(|key| names(&read, key));
    let unproven = with.into_iter().filter(|key| !names(&proven, key));
    (idle, unproven.collect())
}

/// Every difference between the lists and the program text.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<Finding> {
    let (idle, unproven) = lists(tree);
    let mut found = Vec::new();
    for (path, right, reason) in [
        (IDLE, idle, "no program reads this key"),
        (UNPROVEN, unproven, "no test names this key"),
    ] {
        let had = listed(tree, path);
        for key in right.symmetric_difference(&had) {
            let gone = had.contains(key);
            let reason = if gone { "take it off the list" } else { reason };
            found.push(Finding::new(RULE, path, 0, key, reason));
        }
    }
    found
}
