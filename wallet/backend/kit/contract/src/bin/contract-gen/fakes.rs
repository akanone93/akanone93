// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refuses a program that contains a fake (`DLV-007`), from the output of `cargo metadata`.
//!
//! Every crate of a workspace is taken alone, a program with all of its features and a library
//! with its ordinary ones: `cargo` joins the features of a whole workspace, and there a test
//! switches the fakes on. Followed are the dependencies that a crate is built from, never those
//! of tests.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kit_contract::Value;

use crate::fields::{list, text};

/// The crate whose features hold the script of the fakes and the suite.
const KIT: &str = "kit-contract";

/// The features of that crate that no program has.
const FOR_TESTS: [&str; 2] = ["fake", "suite"];

fn is_fake(name: &str) -> bool {
    name.ends_with("-fake") || name.ends_with("_fake")
}

/// Enabled features by the ID of a crate.
type Enabled<'a> = BTreeMap<&'a str, BTreeSet<String>>;

struct Workspace<'a> {
    packages: BTreeMap<&'a str, &'a Value>,
    /// The IDs of the crates that each crate was resolved to.
    resolved: BTreeMap<&'a str, Vec<&'a str>>,
    members: Vec<&'a str>,
}

impl<'a> Workspace<'a> {
    fn of(metadata: &'a Value) -> Result<Self, String> {
        let packages = list(metadata, "packages");
        let nodes = list(metadata.get("resolve").unwrap_or(&Value::Null), "nodes");
        let ids = |node: &'a Value| {
            list(node, "deps")
                .iter()
                .map(|dep| text(dep, "pkg"))
                .collect()
        };
        let members: Vec<&str> = list(metadata, "workspace_members")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if packages.is_empty() || nodes.is_empty() || members.is_empty() {
            return Err("this is no output of cargo metadata with its resolution".to_owned());
        }
        Ok(Self {
            packages: packages.iter().map(|p| (text(p, "id"), p)).collect(),
            resolved: nodes.iter().map(|n| (text(n, "id"), ids(n))).collect(),
            members,
        })
    }

    fn name(&self, id: &str) -> &'a str {
        self.packages
            .get(id)
            .map_or("", |package| text(package, "name"))
    }

    /// All features that these switch on, with `dep:` and `crate/feature` as they are written.
    fn closed(&self, id: &str, first: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        let table = self.packages.get(id).and_then(|p| p.get("features"));
        let mut all = BTreeSet::new();
        let mut open: Vec<String> = first.into_iter().collect();
        while let Some(feature) = open.pop() {
            let more = table.map_or(&[][..], |table| list(table, &feature));
            open.extend(more.iter().filter_map(Value::as_str).map(str::to_owned));
            if !all.insert(feature) {
                open.retain(|next| !all.contains(next));
            }
        }
        all
    }

    /// The features with which a crate is taken: a program with all, so that none of them can
    /// bring a fake in; a library with the ordinary ones, because its feature for the suite is
    /// switched on by tests alone. The crate that declares the features of the tests has a
    /// generator and counts as a library.
    fn taken_with(&self, id: &str) -> BTreeSet<String> {
        let package = self.packages.get(id);
        let targets = package.map_or(&[][..], |package| list(package, "targets"));
        let mut kinds = targets.iter().flat_map(|target| list(target, "kind"));
        let is_program = kinds.any(|kind| kind == "bin") && self.name(id) != KIT;
        let table = package
            .and_then(|p| p.get("features"))
            .and_then(Value::as_object);
        let names = table.into_iter().flat_map(|table| table.keys().cloned());
        self.closed(id, names.filter(|name| is_program || name == "default"))
    }

    /// The crates that this one is built from, each with the features that it asks for.
    fn built_from(&self, id: &str, enabled: &BTreeSet<String>) -> Vec<(&'a str, Vec<String>)> {
        let Some(package) = self.packages.get(id) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for dependency in list(package, "dependencies") {
            let name = text(dependency, "name");
            let local = dependency
                .get("rename")
                .and_then(Value::as_str)
                .unwrap_or(name);
            let asks = |feature: &String| {
                let (own, inner) = feature.split_once('/')?;
                (own.trim_end_matches('?') == local).then(|| inner.to_owned())
            };
            let asked: Vec<String> = enabled.iter().filter_map(asks).collect();
            let optional = dependency.get("optional") == Some(&Value::Bool(true));
            let is_on = enabled.contains(local)
                || enabled.contains(&format!("dep:{local}"))
                || enabled.iter().any(|f| f.starts_with(&format!("{local}/")));
            if text(dependency, "kind") == "dev" || optional && !is_on {
                continue;
            }
            let given = list(dependency, "features")
                .iter()
                .filter_map(Value::as_str);
            let mut features: Vec<String> = given.map(str::to_owned).chain(asked).collect();
            if dependency.get("uses_default_features") != Some(&Value::Bool(false)) {
                features.push("default".to_owned());
            }
            let resolved = self.resolved.get(id).into_iter().flatten();
            let own = resolved.filter(|other| self.name(other) == name);
            found.extend(own.map(|other| (*other, features.clone())));
        }
        found
    }

    /// Everything that a program contains.
    fn contents(&self, program: &'a str) -> Enabled<'a> {
        let mut all = Enabled::new();
        let mut open = vec![(program, self.taken_with(program))];
        while let Some((id, features)) = open.pop() {
            let known = all.contains_key(id);
            let own = all.entry(id).or_default();
            let before = own.len();
            own.extend(features);
            if known && own.len() == before {
                continue;
            }
            for (other, features) in self.built_from(id, own) {
                open.push((other, self.closed(other, features)));
            }
        }
        all
    }
}

/// Findings for one workspace: each program with the fake that it contains.
fn findings(metadata: &str) -> Result<Vec<String>, String> {
    let metadata: Value = serde_json::from_str(metadata).map_err(|e| e.to_string())?;
    let workspace = Workspace::of(&metadata)?;
    let mut found = Vec::new();
    let programs = workspace.members.iter();
    for program in programs.filter(|id| !is_fake(workspace.name(id))) {
        let own = workspace.name(program);
        for (id, features) in workspace.contents(program) {
            let name = workspace.name(id);
            if is_fake(name) {
                found.push(format!("{own} contains the fake {name}"));
            }
            for feature in FOR_TESTS.iter().filter(|_| name == KIT) {
                if features.contains(*feature) {
                    found.push(format!("{own} contains {KIT} with the feature {feature}"));
                }
            }
        }
    }
    Ok(found)
}

/// Checks the workspaces of these files.
pub(crate) fn check(files: &[String]) -> Result<String, String> {
    let mut found = Vec::new();
    for file in files {
        let text = crate::output::load(Path::new(file))?;
        let own = findings(&text).map_err(|fault| format!("{file}: {fault}"))?;
        found.extend(own);
    }
    if found.is_empty() {
        Ok(format!(
            "no program of {} workspaces contains a fake",
            files.len()
        ))
    } else {
        Err(found.join("\n"))
    }
}

#[cfg(test)]
#[path = "fakes_tests.rs"]
mod tests;
