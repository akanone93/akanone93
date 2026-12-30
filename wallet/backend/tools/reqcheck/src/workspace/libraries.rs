// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Libraries: what the lock files bring in is named in the lists of `wallet/supply-chain/`.

use std::collections::BTreeSet;

use super::toml::{self, Table, Value, table_at};

/// The lists below `wallet/`, each with the table that names the libraries: those that a manifest
/// may name, and those that come with them.
pub const LISTS: [(&str, &str); 2] = [
    ("supply-chain/approved.toml", "libraries"),
    ("supply-chain/known.toml", "crates"),
];

/// Name and version of every library in the given lock files that comes from outside.
#[must_use]
pub fn locked(locks: &[(String, String)]) -> BTreeSet<(String, String)> {
    let read: Vec<Table> = locks
        .iter()
        .filter_map(|(_, text)| toml::read(text).ok())
        .collect();
    read.iter()
        .filter_map(|root| root.get("package"))
        .flat_map(Value::list)
        .filter_map(Value::table)
        .filter(|package| package.contains_key("source"))
        .filter_map(|package| {
            let text = |key| Some(package.get(key)?.text()?.to_owned());
            Some((text("name")?, text("version")?))
        })
        .collect()
}

/// Findings for lock files that cannot be read, for a list that is missing, and for a library
/// that stands in no list (`ARC-090`). `lists` holds the files that exist, by their paths below
/// `wallet/`. That a library with unsafe code has its reason is checked by `make wallet-supply`.
#[must_use]
pub fn library_findings(locks: &[(String, String)], lists: &[(String, String)]) -> Vec<String> {
    let mut findings: Vec<String> = locks
        .iter()
        .filter_map(|(path, text)| Some(format!("wallet/{path}: {}", toml::read(text).err()?)))
        .collect();
    let mut listed = BTreeSet::new();
    for (list, table) in LISTS {
        let text = lists.iter().find(|(path, _)| path == list);
        let read = text.and_then(|(_, text)| toml::read(text).ok());
        match read.as_ref().and_then(|root| table_at(root, &[table])) {
            Some(names) => listed.extend(names.keys().cloned()),
            None => findings.push(format!(
                "wallet/{list}: the list of libraries is missing or cannot be read"
            )),
        }
    }
    findings.extend(
        locked(locks)
            .iter()
            .filter(|(name, _)| !listed.contains(name))
            .map(|(name, version)| {
                format!("`{name}` {version}: stands in no list of wallet/supply-chain/")
            }),
    );
    findings
}
