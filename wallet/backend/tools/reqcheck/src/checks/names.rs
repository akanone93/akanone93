// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-07: every name is defined once, and every name used is defined.

use crate::tree::has_extension;
use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use crate::docs::table::{prose, ticked};
use crate::docs::{DOCS, Documents, Kind};
use crate::tree::Tree;

/// What a backticked text names, if its form says so without doubt.
#[derive(Debug, Clone, Copy)]
enum Use {
    Operation,
    EventOrSetting,
    Permission,
    Error,
}

pub(super) fn check(tree: &Tree, docs: &Documents, found: &mut Vec<Finding>) {
    let mut defined: BTreeMap<(Kind, &str), &str> = BTreeMap::new();
    let mut packages: BTreeSet<&str> = docs.packages.iter().map(String::as_str).collect();
    for d in &docs.definitions {
        if d.kind == Kind::Right {
            continue;
        }
        if let Some(first) = defined.insert((d.kind, &d.name), &d.file) {
            let reason = format!("define the name in one place only; also in {first}");
            found.push(Finding::new("RC-07", &d.file, d.line, &d.name, &reason));
        }
        if matches!(d.kind, Kind::Setting | Kind::Event | Kind::Operation) {
            packages.extend(d.name.split_once('.').map(|(p, _)| p));
        }
    }
    let docs_files = tree.files.iter().filter(|(p, _)| p.starts_with(DOCS));
    for (path, text) in docs_files.filter(|(p, _)| has_extension(p, "md")) {
        for (line, content) in prose(text) {
            for name in ticked(content) {
                if ends_a_range(content, name) {
                    continue;
                }
                let Some(used) = classify(name, &packages) else {
                    continue;
                };
                let has = |k| defined.contains_key(&(k, name));
                let known = match used {
                    Use::Operation => has(Kind::Operation),
                    Use::EventOrSetting => has(Kind::Event) || has(Kind::Setting),
                    Use::Permission => has(Kind::Permission),
                    Use::Error => has(Kind::Error),
                };
                if !known {
                    let reason = "define the name in its module file, or correct it here";
                    found.push(Finding::new("RC-07", path, line, name, reason));
                }
            }
        }
    }
}

/// Whether the name is a bound of a range of error codes, such as `a` to `b`.
fn ends_a_range(line: &str, name: &str) -> bool {
    name.starts_with("WLT-")
        && (line.contains(&format!("`{name}` to `WLT-"))
            || line.contains(&format!("` to `{name}`")))
}

fn is_word(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn classify(name: &str, packages: &BTreeSet<&str>) -> Option<Use> {
    if let Some(number) = name.strip_prefix("WLT-") {
        return (number.len() == 4 && number.bytes().all(|b| b.is_ascii_digit()))
            .then_some(Use::Error);
    }
    let parts: Vec<&str> = name.split('.').collect();
    match parts.as_slice() {
        ["wallet", package, action] if packages.contains(package) => {
            let lower = action.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            (lower && !action.is_empty()).then_some(Use::Permission)
        }
        [package, object] if packages.contains(package) && is_word(object) => {
            if object.starts_with(|c: char| c.is_ascii_uppercase()) {
                Some(Use::Operation)
            } else {
                object
                    .bytes()
                    .any(|b| b.is_ascii_uppercase())
                    .then_some(Use::EventOrSetting)
            }
        }
        _ => None,
    }
}
