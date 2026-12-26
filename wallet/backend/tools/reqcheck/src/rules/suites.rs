// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `VER-004`: a suite under `wallet/test/` depends on no crate of the repository but the
//! published interfaces and `proofs`. `VER-124`: tests of the watch, the guard and
//! `wallet-verify` import nothing of the engine.

use crate::checks::Finding;
use crate::tree::Tree;
use crate::workspace::toml::{Table, Value, read};

/// The only crates of the repository that a suite may name, with the end of their path.
const PUBLISHED: [(&str, &str); 2] = [("proofs", "proofs"), ("kit-proto", "backend/kit/proto")];
const CHECKED: [&str; 2] = ["wallet/watch/", "wallet/guard/"];
const ENGINE: [&str; 2] = ["backend/modules/", "backend/parts/"];
const ENGINE_CRATES: [&str; 4] = ["engine-part", "movement", "ledger", "pricing-limits"];

/// Every dependency of a manifest, of all kinds and targets, as (name, entry).
fn dependencies<'a>(table: &'a Table, found: &mut Vec<(&'a str, &'a Value)>) {
    for (key, value) in table {
        let Some(inner) = value.table() else {
            continue;
        };
        if key.ends_with("dependencies") {
            found.extend(inner.iter().map(|(n, v)| (n.as_str(), v)));
        } else {
            dependencies(inner, found);
        }
    }
}

fn text_of<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.table()?.get(key)?.text()
}

/// Whether a suite may not name this dependency: a path or workspace entry that is not
/// published, or a git source.
fn foreign(name: &str, entry: &Value) -> bool {
    let Some(table) = entry.table() else {
        return false;
    };
    let name = text_of(entry, "package").unwrap_or(name);
    let published = text_of(entry, "path").is_some_and(|path| {
        PUBLISHED
            .iter()
            .any(|(n, end)| *n == name && path.ends_with(end))
    });
    ["path", "workspace", "git"]
        .iter()
        .any(|k| table.contains_key(*k))
        && !published
}

fn of_engine(name: &str, entry: &Value) -> bool {
    let name = text_of(entry, "package").unwrap_or(name);
    ENGINE_CRATES.contains(&name)
        || text_of(entry, "path").is_some_and(|p| ENGINE.iter().any(|e| p.contains(e)))
}

fn manifest(path: &str, text: &str, found: &mut Vec<Finding>) {
    let suite = path.starts_with("wallet/test/");
    let checked = CHECKED.iter().any(|c| path.starts_with(c));
    if !(suite || checked) {
        return;
    }
    let rule = if suite { "VER-004" } else { "VER-124" };
    let table = match read(text) {
        Ok(table) => table,
        Err(reason) => return found.push(Finding::new(rule, path, 0, "manifest", &reason)),
    };
    let mut entries = Vec::new();
    dependencies(&table, &mut entries);
    for (name, entry) in entries {
        if suite && foreign(name, entry) {
            let reason = "a suite uses only published interfaces and proofs";
            found.push(Finding::new(rule, path, 0, name, reason));
        } else if checked && of_engine(name, entry) {
            let reason = "a check of the engine imports nothing of it";
            found.push(Finding::new(rule, path, 0, name, reason));
        }
    }
}

/// Every dependency that breaks `VER-004` or `VER-124`.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<Finding> {
    let mut found = Vec::new();
    for (path, text) in &tree.files {
        if path.ends_with("/Cargo.toml") {
            manifest(path, text, &mut found);
            continue;
        }
        let suite = path.starts_with("wallet/test/") && !path.starts_with("wallet/test/suites/");
        let outside = |l: &str| {
            (l.contains("include!(") || l.contains("#[path") || l.contains("from \""))
                && l.contains("../../")
        };
        if suite && text.lines().any(outside) {
            let reason = "a suite takes no source from outside itself";
            found.push(Finding::new("VER-004", path, 0, "source", reason));
        }
        // Other manifests of a suite would hide dependencies from this rule.
        if suite && (path.ends_with("/package.json") || path.ends_with("pubspec.yaml")) {
            let reason = "this rule reads Cargo manifests only; extend it first";
            found.push(Finding::new("VER-004", path, 0, "manifest", reason));
        }
    }
    found
}
