// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Settings of the tools: one shared file each, with the disallowed calls and types of
//! rust-standards.md §1, and nothing that loosens them from the side.

use std::collections::{BTreeMap, BTreeSet};

use super::libraries;
use super::manifests::direct_dependencies;
use super::toml::{self, Table, Value};

/// Files that configure the tools once, for every workspace.
pub const SHARED_SETTINGS: [&str; 3] = ["clippy.toml", "rustfmt.toml", "rust-toolchain.toml"];

/// Names under which the same tools would read other settings.
const OTHER_SETTINGS: [&str; 3] = [".clippy.toml", ".rustfmt.toml", "rust-toolchain"];

/// Settings of cargo that a file `.cargo/config.toml` may hold. None is needed today: such a file
/// can switch every lint off (`--cap-lints`) and exchange compiler and libraries.
const CARGO_SETTINGS: &str = "";

/// One entry that `clippy.toml` must hold: a path that product code may not use.
#[derive(Debug, Clone, Copy)]
pub struct Disallowed {
    /// `disallowed-methods` or `disallowed-types`.
    pub list: &'static str,
    /// The path as clippy resolves it.
    pub path: &'static str,
    /// For a library: the beginning of the version with which clippy was seen to refuse the path.
    /// None for the standard library, where clippy itself reports a path that does not exist.
    pub proven: Option<&'static str>,
}

/// Findings for tool settings, given as paths relative to `wallet/`: a shared file that is
/// missing, or a second file that would override it (`QLT-051`).
#[must_use]
pub fn settings_findings(paths: &[String]) -> Vec<String> {
    let mut findings: Vec<String> = SHARED_SETTINGS
        .iter()
        .filter(|name| !paths.iter().any(|path| path == *name))
        .map(|name| format!("wallet/{name}: missing"))
        .collect();
    for path in paths {
        let name = path.rsplit('/').next().unwrap_or_default();
        let nested = path.contains('/') && SHARED_SETTINGS.contains(&name);
        if nested || OTHER_SETTINGS.contains(&name) {
            findings.push(format!("wallet/{path}: overrides the shared settings"));
        }
    }
    findings
}

/// Whether cargo would read this file as its settings.
#[must_use]
pub fn is_cargo_settings(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default();
    parts.next() == Some(".cargo") && matches!(name, "config" | "config.toml")
}

/// Findings for settings of cargo that hold anything but the permitted content (`ARC-090`).
#[must_use]
pub fn cargo_settings_findings(path: &str, text: &str) -> Vec<String> {
    if !is_cargo_settings(path) || toml::read(text) == toml::read(CARGO_SETTINGS) {
        return Vec::new();
    }
    vec![format!("{path}: settings of cargo that are not permitted")]
}

/// Findings for `clippy.toml`: another setting than the known ones, an entry that is missing, not
/// expected or without a reason, and `allow-invalid` where clippy can resolve the path
/// (`QLT-051`).
#[must_use]
pub fn clippy_findings(text: &str, expected: &[Disallowed]) -> Vec<String> {
    let root = match toml::read(text) {
        Ok(root) => root,
        Err(error) => return vec![format!("wallet/clippy.toml: {error}")],
    };
    let mut findings = Vec::new();
    let mut open: BTreeMap<(&str, &str), bool> = expected
        .iter()
        .map(|entry| ((entry.list, entry.path), entry.proven.is_some()))
        .collect();
    for (key, value) in &root {
        match (key.as_str(), value) {
            ("allow-unwrap-in-tests" | "allow-expect-in-tests", Value::Flag(true)) => {}
            ("disallowed-methods" | "disallowed-types", Value::List(entries)) => {
                for entry in entries {
                    findings.extend(entry_finding(key, entry, &mut open));
                }
            }
            _ => findings.push(format!("wallet/clippy.toml: `{key}` is not expected")),
        }
    }
    findings.extend(
        open.keys()
            .map(|(list, path)| format!("wallet/clippy.toml: `{path}` is missing in {list}")),
    );
    findings
}

fn entry_finding(
    list: &str,
    entry: &Value,
    open: &mut BTreeMap<(&str, &str), bool>,
) -> Option<String> {
    let empty = Table::new();
    let entry = entry.table().unwrap_or(&empty);
    let path = entry.get("path").and_then(Value::text).unwrap_or_default();
    let finding = |what: &str| Some(format!("wallet/clippy.toml: `{path}` {what}"));
    let library = open
        .keys()
        .find(|(l, p)| *l == list && *p == path)
        .copied()
        .and_then(|key| open.remove(&key));
    let Some(library) = library else {
        return finding("is not expected, or stands twice");
    };
    let reason = entry
        .get("reason")
        .and_then(Value::text)
        .unwrap_or_default();
    let known = ["path", "reason", "allow-invalid"];
    if reason.is_empty() || entry.keys().any(|key| !known.contains(&key.as_str())) {
        return finding("needs a reason and nothing else");
    }
    if entry.contains_key("allow-invalid") && !library {
        return finding("is of the standard library and must resolve");
    }
    None
}

/// Findings for entries of libraries that a crate uses in a version with which nobody has seen
/// clippy refuse the path: `allow-invalid` would hide a wrong spelling (`QLT-051`).
#[must_use]
pub fn unproven_findings(
    expected: &[Disallowed],
    manifests: &[(String, String)],
    locks: &[(String, String)],
) -> Vec<String> {
    let used: BTreeSet<String> = manifests
        .iter()
        .flat_map(|(_, text)| direct_dependencies(text))
        .collect();
    let locked = libraries::locked(locks);
    let mut findings = Vec::new();
    for entry in expected {
        let library = entry.path.split("::").next().unwrap_or_default();
        let library = library.replace('_', "-");
        let Some(proven) = entry.proven.filter(|_| used.contains(&library)) else {
            continue;
        };
        let begin = format!("{proven}.");
        for (_, version) in locked.iter().filter(|(name, _)| *name == library) {
            if !version.starts_with(&begin) {
                findings.push(format!(
                    "wallet/clippy.toml: nobody has seen clippy refuse `{}` with version {version}",
                    entry.path
                ));
            }
        }
    }
    findings
}
