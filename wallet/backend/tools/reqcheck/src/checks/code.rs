// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-08: the names in the code are the names in the module files.

use crate::tree::has_extension;
use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use crate::docs::{Documents, Kind};
use crate::tree::Tree;

const OWN: &str = "wallet/backend/tools/reqcheck/";

pub(super) fn check(tree: &Tree, docs: &Documents, found: &mut Vec<Finding>) {
    let of = |kind| docs.definitions.iter().filter(move |d| d.kind == kind);
    let errors: BTreeMap<&str, &str> = of(Kind::Error)
        .map(|d| (d.name.as_str(), d.reason.as_str()))
        .collect();
    let operations: BTreeSet<&str> = of(Kind::Operation).map(|d| d.name.as_str()).collect();
    let mut declared = BTreeSet::new();
    let mut services = BTreeMap::new();
    for (path, text) in &tree.files {
        if path.starts_with(OWN) || path.starts_with("wallet/docs/") {
            continue;
        }
        if has_extension(path, "proto") {
            for (line, package, name) in rpcs(text, &mut services, path) {
                let full = format!("{package}.{name}");
                if !operations.contains(full.as_str()) {
                    let reason = "name the operation as its module file does";
                    found.push(Finding::new("RC-08", path, line, &full, reason));
                }
                declared.insert(full);
            }
        }
        if has_extension(path, "rs") || has_extension(path, "proto") {
            codes(path, text, &errors, found);
        }
    }
    for d in of(Kind::Operation) {
        let package = d.name.split_once('.').map_or("", |(p, _)| p);
        if let Some(file) = services.get(package)
            && !declared.contains(&d.name)
        {
            let reason = format!("declare the operation in {file}");
            found.push(Finding::new("RC-08", &d.file, d.line, &d.name, &reason));
        }
    }
}

/// The calls of the services of one interface file, as line, package and name.
fn rpcs(
    text: &str,
    services: &mut BTreeMap<String, String>,
    path: &str,
) -> Vec<(usize, String, String)> {
    let mut package = String::new();
    let mut calls = Vec::new();
    for (line, content) in (1_usize..).zip(text.lines()) {
        let content = content.trim_start();
        if let Some(service) = content.strip_prefix("service ") {
            let name = service.split([' ', '{']).next().unwrap_or_default();
            package = name.trim_end_matches("Service").to_ascii_lowercase();
            services.insert(package.clone(), path.to_owned());
        } else if let Some(call) = content.strip_prefix("rpc ") {
            let name = call.split(['(', ' ']).next().unwrap_or_default();
            calls.push((line, package.clone(), name.to_owned()));
        }
    }
    calls
}

fn codes(path: &str, text: &str, errors: &BTreeMap<&str, &str>, found: &mut Vec<Finding>) {
    for (line, content) in (1_usize..).zip(text.lines()) {
        for (start, _) in content.match_indices("\"WLT-") {
            let rest = content.get(start..).unwrap_or_default();
            let Some(code) = rest.split('"').nth(1) else {
                continue;
            };
            if code.len() != 8 {
                continue;
            }
            let Some(reason) = errors.get(code) else {
                let what = "use a code of the module files";
                found.push(Finding::new("RC-08", path, line, code, what));
                continue;
            };
            let other = content.split('"').skip(1).step_by(2).any(|s| {
                s != *reason
                    && s.contains('_')
                    && s.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
            });
            if other {
                let what = format!("use the reason {reason} of the module file");
                found.push(Finding::new("RC-08", path, line, code, &what));
            }
        }
    }
}
