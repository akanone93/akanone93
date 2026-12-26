// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules that hold the tests, run over the repository. `WALLET_PICTURE=add` stores what
//! may be stored: a shorter list, a new line of an interface, a digest whose row changed.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use reqcheck::checks::Finding;
use reqcheck::rules::{
    abilities, against_list, error_codes, interfaces, quarantine, real_data, suites,
};
use reqcheck::tree::Tree;

/// Lengths of the lists. A list only shrinks: lower its number with it, never raise it.
const REAL_DATA: usize = 137;
const UNTESTED_ERRORS: usize = 167;
const NOT_RUN: usize = 13;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

fn tree() -> &'static Tree {
    static TREE: OnceLock<Tree> = OnceLock::new();
    TREE.get_or_init(|| Tree::load(&root()).unwrap())
}

fn stored(name: &str) -> Option<String> {
    std::fs::read_to_string(root().join("wallet/test/suites").join(name)).ok()
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test of a repository tool, no part of a cell"
)]
fn adding() -> bool {
    std::env::var("WALLET_PICTURE").is_ok_and(|v| v == "add")
}

fn list(rule: &'static str, name: &str, found: Vec<(String, Finding)>, length: usize) {
    let file = format!("wallet/test/suites/{name}");
    let old: Option<BTreeSet<String>> = stored(name).map(|t| ::serde_json::from_str(&t).unwrap());
    if adding() {
        let now: BTreeSet<&String> = found.iter().map(|(k, _)| k).collect();
        let kept: Vec<&&String> = now
            .iter()
            .filter(|k| old.as_ref().is_none_or(|old| old.contains(**k)))
            .collect();
        let text = ::serde_json::to_string_pretty(&kept).unwrap();
        std::fs::write(root().join(&file), text + "\n").unwrap();
        return;
    }
    let old = old.unwrap_or_default();
    let count = old.len();
    let wrong = against_list(rule, &file, found, &old);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(count, length, "lower the number with the list");
}

// Verifies: VER-021.
#[test]
fn no_program_text_holds_a_number_or_address_of_a_person() {
    let found = real_data::findings(tree());
    list("VER-021", "real-data.json", found, REAL_DATA);
}

// Verifies: VER-005.
#[test]
fn every_error_code_stands_in_a_test() {
    let found = error_codes::findings(tree());
    list("VER-005", "untested-errors.json", found, UNTESTED_ERRORS);
}

// Verifies: VER-004, VER-124.
#[test]
fn suites_and_checks_depend_on_nothing_that_they_judge() {
    let wrong = suites::findings(tree());
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// Verifies: VER-131, VER-132.
#[test]
fn every_switched_off_test_is_registered() {
    #[expect(
        clippy::disallowed_methods,
        reason = "the age of a quarantine is counted in days of the calendar"
    )]
    let now = std::time::SystemTime::now();
    let seconds = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let today = i64::try_from(seconds.checked_div(86_400).unwrap()).unwrap();
    let wrong = quarantine::findings(tree(), today);
    assert!(wrong.is_empty(), "{wrong:#?}");
    let register: ::serde_json::Value =
        ::serde_json::from_str(&stored("quarantine.json").unwrap()).unwrap();
    let not_run = register.get("notRun").and_then(|v| v.as_array()).unwrap();
    assert_eq!(not_run.len(), NOT_RUN, "lower the number with the list");
}

/// The pictures of the interface files under `folder`, by file.
fn protos(folder: &Path, pictures: &mut BTreeMap<String, BTreeSet<String>>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            protos(&path, pictures);
        } else if path.extension().is_some_and(|e| e == "proto") {
            let text = std::fs::read_to_string(&path).unwrap();
            let file = path.strip_prefix(root().join("wallet/proto")).unwrap();
            let name = file.with_extension("txt").display().to_string();
            let read = interfaces::picture(&text).map_err(|e| format!("{name}: {e}"));
            pictures.insert(name.replace('/', "-"), read.unwrap());
        }
    }
}

// Verifies: DLV-005.
#[test]
fn published_interfaces_only_grow() {
    let mut pictures = BTreeMap::new();
    protos(&root().join("wallet/proto"), &mut pictures);
    let now: BTreeSet<&String> = pictures.values().flatten().collect();
    let folder = root().join("wallet/test/suites/interfaces");
    let mut old: BTreeSet<String> = BTreeSet::new();
    for entry in std::fs::read_dir(&folder).into_iter().flatten() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        old.extend(text.lines().map(str::to_owned));
    }
    // A line may move to another file; it may not leave.
    let gone: Vec<_> = old.iter().filter(|l| !now.contains(l)).collect();
    assert!(gone.is_empty(), "removed or changed: {gone:#?}");
    if adding() {
        std::fs::create_dir_all(&folder).unwrap();
        for (name, lines) in &pictures {
            // Plain lines: commas and quotes make secret scanners read the next name as a value.
            let text: Vec<&str> = lines.iter().map(String::as_str).collect();
            std::fs::write(folder.join(name), text.join("\n") + "\n").unwrap();
        }
        return;
    }
    let new: Vec<_> = now.iter().filter(|l| !old.contains(**l)).collect();
    assert!(new.is_empty(), "store with WALLET_PICTURE=add: {new:#?}");
}

// Verifies: BRC-005.
#[test]
fn a_new_ability_of_a_part_changes_its_row() {
    let now = abilities::now(tree());
    assert!(now.len() > 20, "the registers are not read");
    let old: BTreeMap<String, (String, String)> = stored("abilities.json")
        .map_or_else(BTreeMap::new, |t| ::serde_json::from_str(&t).unwrap());
    if adding() {
        let text = ::serde_json::to_string_pretty(&abilities::accepted(&now, &old)).unwrap();
        let path = root().join("wallet/test/suites/abilities.json");
        std::fs::write(path, text + "\n").unwrap();
        return;
    }
    let wrong = abilities::findings(&now, &old);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
