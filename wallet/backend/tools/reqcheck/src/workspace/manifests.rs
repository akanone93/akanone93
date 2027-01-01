// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Manifests: every crate inherits the lints, belongs to a known workspace and is compiled.

use std::collections::BTreeSet;

use super::toml::{self, Table, Value, table_at};

/// Folders below `wallet/` that are Cargo workspaces. `mk/wallet.mk` runs the gates in each of
/// them; a workspace elsewhere would never be compiled and is refused.
pub const WORKSPACES: [&str; 5] = ["proofs", "backend", "guard", "watch", "recovery"];

/// Tables of a manifest that the check understands. Others can exchange libraries or switch on
/// functions of the compiler that are not released.
const TABLES: [&str; 14] = [
    "package",
    "workspace",
    "lints",
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
    "target",
    "features",
    "lib",
    "bin",
    "test",
    "bench",
    "example",
    "profile",
];

/// Keys of `[workspace]` that the check understands. `exclude` and `default-members` would take
/// crates out of the gates.
const WORKSPACE_KEYS: [&str; 5] = ["resolver", "members", "package", "lints", "dependencies"];

const DEPENDENCIES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Findings for one manifest of the wallet system: a form or table that is not understood, a
/// package that does not inherit exactly the workspace lints, a workspace that does not forbid
/// unsafe code, and a program or library whose code lies outside `src/` (`ARC-090`).
#[must_use]
pub fn manifest_findings(path: &str, manifest: &str) -> Vec<String> {
    let root = match toml::read(manifest) {
        Ok(root) => root,
        Err(error) => return vec![format!("{path}: {error}")],
    };
    let mut findings = unknown_keys(path, &root, &TABLES);
    if !root.contains_key("package") && !root.contains_key("workspace") {
        findings.push(format!("{path}: neither a package nor a workspace"));
    }
    let inherited = Table::from([("workspace".to_owned(), Value::Flag(true))]);
    if root.contains_key("package") && table_at(&root, &["lints"]) != Some(&inherited) {
        findings.push(format!(
            "{path}: the crate does not inherit the workspace lints"
        ));
    }
    if let Some(workspace) = table_at(&root, &["workspace"]) {
        findings.extend(unknown_keys(path, workspace, &WORKSPACE_KEYS));
        let unsafe_code =
            table_at(workspace, &["lints", "rust"]).and_then(|t| t.get("unsafe_code"));
        if unsafe_code.and_then(Value::text) != Some("forbid") {
            findings.push(format!(
                "{path}: the workspace does not set unsafe_code to \"forbid\""
            ));
        }
    }
    findings.extend(code_elsewhere(path, &root));
    findings
}

fn unknown_keys(path: &str, table: &Table, known: &[&str]) -> Vec<String> {
    table
        .keys()
        .filter(|key| !known.contains(&key.as_str()))
        .map(|key| format!("{path}: `{key}` is not permitted in a manifest"))
        .collect()
}

/// Only code in `src/` is judged as product code, so a library or program must lie there.
fn code_elsewhere(path: &str, root: &Table) -> Vec<String> {
    let library = root.get("lib").into_iter();
    let programs = root.get("bin").map_or_default(Value::list);
    library
        .chain(programs)
        .filter_map(|target| target.table()?.get("path")?.text())
        .filter(|code| !code.starts_with("src/") || code.contains(".."))
        .map(|code| format!("{path}: the code of `{code}` lies outside src/"))
        .collect()
}

/// Findings across all manifests, given with paths relative to `wallet/`: a workspace that the
/// gates do not know, and a crate that is no member of a known one and is never compiled
/// (`ARC-090`).
#[must_use]
pub fn membership_findings(manifests: &[(String, String)]) -> Vec<String> {
    let read: Vec<(&str, Table)> = manifests
        .iter()
        .filter_map(|(path, text)| Some((folder(path), toml::read(text).ok()?)))
        .collect();
    let mut findings = Vec::new();
    for (folder, table) in &read {
        let own_workspace = table.contains_key("workspace");
        if own_workspace && !WORKSPACES.contains(folder) {
            findings.push(format!(
                "wallet/{folder}: a workspace that no gate compiles; known are {WORKSPACES:?}"
            ));
        }
        if !own_workspace && !is_member(folder, &read) {
            findings.push(format!(
                "wallet/{folder}: no member of a workspace; no gate compiles it"
            ));
        }
    }
    findings
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn is_member(crate_folder: &str, manifests: &[(&str, Table)]) -> bool {
    WORKSPACES.iter().any(|workspace| {
        let inside = crate_folder
            .strip_prefix(workspace)
            .and_then(|rest| rest.strip_prefix('/'));
        manifests
            .iter()
            .filter(|(folder, _)| folder == workspace)
            .filter_map(|(_, table)| table_at(table, &["workspace"])?.get("members"))
            .flat_map(Value::list)
            .filter_map(Value::text)
            .any(|pattern| match pattern.strip_prefix("../") {
                // Beside the workspace: the connectors stand outside `backend/`.
                Some(beside) => inside.is_none() && matches(beside, crate_folder),
                None => inside.is_some_and(|place| matches(pattern, place)),
            })
    })
}

/// Whether a member pattern covers a folder. Only `*` for one whole folder name is understood;
/// every other sign counts as itself, so an unknown pattern covers nothing.
fn matches(pattern: &str, place: &str) -> bool {
    let (mut wanted, mut found) = (pattern.split('/'), place.split('/'));
    loop {
        match (wanted.next(), found.next()) {
            (None, None) => return true,
            (Some(w), Some(f)) if w == "*" || w == f => {}
            _ => return false,
        }
    }
}

/// Findings when `mk/wallet.mk` does not name exactly the known workspaces, in one plain line
/// (`ARC-090`).
#[must_use]
pub fn gate_findings(makefile: &str) -> Vec<String> {
    let expected = format!(
        "WALLET_WORKSPACES := {}",
        WORKSPACES.map(|name| format!("wallet/{name}")).join(" ")
    );
    let set: Vec<&str> = makefile
        .lines()
        .filter(|line| line.contains("WALLET_WORKSPACES") && line.contains('='))
        .filter(|line| !line.contains("$(WALLET_WORKSPACES)"))
        .collect();
    if set == [expected.as_str()] {
        Vec::new()
    } else {
        vec![format!("mk/wallet.mk: needs exactly one line `{expected}`")]
    }
}

/// Findings for workspaces whose lints are not exactly those of `expected`, a text with the
/// tables `[workspace.lints.*]` (`QLT-051`).
#[must_use]
pub fn differing_lints(workspaces: &[(String, String)], expected: &str) -> Vec<String> {
    let lints = |text: &str| {
        let root = toml::read(text).ok()?;
        table_at(&root, &["workspace", "lints"]).cloned()
    };
    let Some(wanted) = lints(expected) else {
        return vec!["the expected lints cannot be read".to_owned()];
    };
    if workspaces.is_empty() {
        return vec!["no workspace was found".to_owned()];
    }
    workspaces
        .iter()
        .filter(|(_, text)| lints(text).as_ref() != Some(&wanted))
        .map(|(path, _)| format!("{path}: the lints differ from rust-standards.md §1"))
        .collect()
}

/// The libraries that a manifest names itself, under their own names and not under new ones.
#[must_use]
pub fn direct_dependencies(manifest: &str) -> BTreeSet<String> {
    let Ok(root) = toml::read(manifest) else {
        return BTreeSet::new();
    };
    let mut places = vec![&root];
    places.extend(table_at(&root, &["workspace"]));
    let targets = table_at(&root, &["target"]).into_iter();
    places.extend(targets.flat_map(|t| t.values().filter_map(Value::table)));
    places
        .iter()
        .flat_map(|place| {
            DEPENDENCIES
                .iter()
                .filter_map(|key| table_at(place, &[key]))
        })
        .flatten()
        .map(|(name, value)| {
            let package = value.table().and_then(|t| t.get("package")?.text());
            package.unwrap_or(name).to_owned()
        })
        .collect()
}
