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
    abilities, against_list, alerts, edge, error_codes, interfaces, one_movement, quarantine,
    readers, real_data, suites,
};
use reqcheck::tree::Tree;

/// Lengths of the lists. A list only shrinks: lower its number with it, never raise it.
const REAL_DATA: usize = 136;
const UNTESTED_ERRORS: usize = 20;
const NOT_RUN: usize = 13;
const IDLE_KEYS: usize = 259;
const UNPROVEN_KEYS: usize = 308;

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

fn one_file(path: &str, text: &str) -> Tree {
    let mut tree = Tree {
        files: BTreeMap::new(),
        root: None,
    };
    tree.files.insert(path.to_owned(), text.to_owned());
    tree
}

// Verifies: ARC-097.
#[test]
fn an_operation_names_its_steps_and_never_two_movements() {
    let found = one_movement::findings(tree());
    assert!(found.is_empty(), "{found:#?}");

    // An operation that pays the shop and charges a fee as two movements.
    let operation = |steps: &str| {
        format!(
            "const PAY: Operation = Operation {{\n    full_name: \"shop.Pay\",\n    \
             effect: Effect::Acts,\n    steps: &[{steps}],\n}};\n"
        )
    };
    let path = "wallet/backend/modules/shop/src/interface/operations.rs";
    let with = |steps: &str, listed: &str| {
        let mut tree = one_file(path, &operation(steps));
        let register = "wallet/registers/money-steps.tsv".to_owned();
        tree.files.insert(register, listed.to_owned());
        one_movement::findings(&tree).len()
    };
    let two = "shop.Pay\tpay_shop\tmoves\nshop.Pay\tcharge_fee\tmoves\n";
    assert_eq!(with("\"pay_shop\", \"charge_fee\"", two), 1);
    assert_eq!(with("\"pay_shop\"", "shop.Pay\tpay_shop\tmoves\n"), 0);
    // Neither a step that nobody has judged, nor none at all, nor one that is gone.
    assert_eq!(with("\"pay_shop\"", ""), 1);
    assert_eq!(with("", ""), 1);
    assert_eq!(with("\"store\"", "shop.Pay\tpay_shop\tmoves\n"), 1);
}

/// `ARC-080` for the parts of the edge that are built.
#[test]
fn a_part_of_the_edge_holds_no_database() {
    let found = edge::findings(tree());
    assert!(found.is_empty(), "{found:#?}");
    let with = |crates: Option<&str>| {
        let mut tree = one_file("wallet/docs/architecture.md", "| Edge | `door` | — |\n");
        let part = "wallet/backend/parts/door/Cargo.toml".to_owned();
        tree.files.insert(part, String::new());
        if let Some(crates) = crates {
            let list = "wallet/registers/parts/door.crates".to_owned();
            tree.files.insert(list, crates.to_owned());
        }
        edge::findings(&tree).len()
    };
    assert_eq!(with(Some("hyper\n")), 0);
    assert_eq!(with(Some("hyper\ntokio_postgres\n")), 1);
    assert_eq!(with(None), 1);
}

// Verifies: QLT-043.
#[test]
fn every_alert_has_a_runbook_and_every_runbook_an_alert() {
    let found = alerts::findings(tree());
    assert!(found.is_empty(), "{found:#?}");
    let with = |code: &str, row: &str| {
        let path = "wallet/backend/modules/shop/src/work.rs";
        let mut tree = one_file(path, &format!("self.staff.raise(\n  \"{code}\", id);"));
        let row = format!("| Alert |\n{row}\n");
        tree.files.insert("wallet/docs/runbooks.md".to_owned(), row);
        alerts::findings(&tree).len()
    };
    let row = "| `shop.closed` | Nobody can buy | Open the shop | [shop](shop.md) |";
    assert_eq!(with("closed", row), 0);
    assert_eq!(with("shop.closed", row), 0);
    assert_eq!(with("shop.open", row), 2);
    assert_eq!(
        with("closed", "| `shop.closed` | Nobody can buy | — | — |"),
        1
    );
}

/// Stores one list of keys with its heading.
fn keep_keys(path: &str, about: &str, keys: &BTreeSet<String>) {
    let head = "# SPDX-FileCopyrightText: 2026 Plux contributors\n\
                # SPDX-License-Identifier: LicenseRef-Wallet-Proprietary\n";
    let lines: Vec<&str> = keys.iter().map(String::as_str).collect();
    let text = format!("{head}# {about}\n{}\n", lines.join("\n"));
    std::fs::write(root().join(path), text).unwrap();
}

// `CFG-113` as far as it goes: the lists name every key that still lacks a reader or a test.
#[test]
fn a_key_without_a_reader_or_a_test_stands_in_a_list_that_only_shrinks() {
    let (idle, unproven) = readers::lists(tree());
    assert_eq!((idle.len(), unproven.len()), (IDLE_KEYS, UNPROVEN_KEYS));
    if adding() {
        let about = "Keys that no program reads (CFG-113). The list only shrinks.";
        keep_keys(readers::IDLE, about, &idle);
        let about = "Keys with a reader that no test names (CFG-113). The list only shrinks.";
        keep_keys(readers::UNPROVEN, about, &unproven);
        return;
    }
    let found = readers::findings(tree());
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_new_key_without_a_reader_is_found_by_its_name() {
    let with = |source: &str, test: &str, idle: &str| {
        let mut tree = one_file(
            "wallet/backend/modules/configuration/src/keys.rs",
            "key(\"dormancy.inactiveMonths\", Days),",
        );
        for (path, text) in [
            ("wallet/backend/modules/shop/src/work.rs", source),
            ("wallet/backend/modules/shop/tests/all.rs", test),
            (readers::IDLE, idle),
        ] {
            tree.files.insert(path.to_owned(), text.to_owned());
        }
        readers::findings(&tree)
    };
    let used = "chosen.law(\"dormancy.inactiveMonths\")";
    let found = with("", "", "");
    assert_eq!(found.first().unwrap().id, "dormancy.inactiveMonths");
    assert_eq!(with("", "", "# list\ndormancy.inactiveMonths\n").len(), 0);
    assert_eq!(with(used, used, "").len(), 0);
    assert_eq!(with(used, "", "").len(), 1);
    assert_eq!(with(used, used, "dormancy.inactiveMonths\n").len(), 1);
}
