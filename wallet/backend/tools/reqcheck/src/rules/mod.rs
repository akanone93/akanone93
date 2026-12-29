// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules that hold the tests. Each judges a tree and lists what may only shrink; the tests of
//! this crate run them over the repository.

pub mod abilities;
pub mod alerts;
pub mod edge;
pub mod error_codes;
pub mod interfaces;
pub mod one_movement;
pub mod quarantine;
pub mod readers;
pub mod real_data;
pub mod suites;

use std::collections::BTreeSet;

use crate::checks::Finding;
use crate::tree::{Tree, has_extension};

/// Folders whose files state the lists and samples themselves, so no rule reads them as tests.
const OWN: [&str; 3] = [
    "wallet/test/suites/",
    "wallet/errors/",
    "wallet/backend/tools/reqcheck/",
];

/// Whether the file is program text that a rule may judge.
#[must_use]
pub fn is_source(path: &str) -> bool {
    ["rs", "ts", "tsx", "dart", "js"]
        .iter()
        .any(|e| has_extension(path, e))
}

fn is_own(path: &str) -> bool {
    OWN.iter().any(|own| path.starts_with(own)) || path.contains("/test-results/")
}

/// The test text of a file: all of a test file, the part from `#[cfg(test)]` on of another
/// Rust file, without comment lines; nothing for the rest.
#[must_use]
pub fn test_text(path: &str, text: &str) -> Option<String> {
    if !is_source(path) || is_own(path) {
        return None;
    }
    let test_file = path.contains("/tests/")
        || path.contains("/test/")
        || path.ends_with("/tests.rs")
        || path.ends_with("_test.dart")
        || path.ends_with(".test.ts")
        || path.ends_with(".test.tsx");
    let part = if test_file {
        text
    } else {
        text.get(text.find("#[cfg(test)]")?..)?
    };
    Some(
        part.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Every test text of the tree with its path.
pub fn test_texts(tree: &Tree) -> impl Iterator<Item = (&str, String)> {
    tree.files
        .iter()
        .filter_map(|(path, text)| Some((path.as_str(), test_text(path, text)?)))
}

/// Holds the findings against a list that can only shrink: a finding that is not listed stays,
/// and a listed entry that no longer occurs is a finding.
#[must_use]
pub fn against_list(
    rule: &'static str,
    list_file: &str,
    found: Vec<(String, Finding)>,
    list: &BTreeSet<String>,
) -> Vec<Finding> {
    let present: BTreeSet<&str> = found.iter().map(|(k, _)| k.as_str()).collect();
    let stale: Vec<Finding> = list
        .iter()
        .filter(|entry| !present.contains(entry.as_str()))
        .map(|entry| Finding::new(rule, list_file, 0, entry, "remove the entry, it is settled"))
        .collect();
    let mut left: Vec<Finding> = found
        .into_iter()
        .filter(|(key, _)| !list.contains(key))
        .map(|(_, finding)| finding)
        .collect();
    left.extend(stale);
    left
}
