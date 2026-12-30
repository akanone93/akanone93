// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Each rule has a sample that breaks it and must fail.

#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use std::collections::BTreeSet;
use std::path::Path;

use reqcheck::rules::{
    abilities, against_list, error_codes, interfaces, quarantine, real_data, suites,
};
use reqcheck::tree::Tree;

fn tree(files: &[(&str, &str)]) -> Tree {
    let mut tree = Tree::default();
    for (path, text) in files {
        tree.files.insert((*path).into(), (*text).into());
    }
    tree
}

fn ids(found: &[reqcheck::checks::Finding]) -> Vec<&str> {
    found.iter().map(|f| f.id.as_str()).collect()
}

// Verifies: VER-021.
#[test]
fn a_real_looking_number_or_address_fails_and_reserved_ones_pass() {
    // Put together here, so that this file holds no such value itself.
    let real = format!("\"+{} {} 123456\" \"jo@{}\"", 25, "1911", "mail.org");
    let kept = "\"+9995 1234567\" \"+12125550100\" \"+447700900123\" \"a@example.com\" x@y.test";
    let tree = tree(&[("wallet/a/tests/t.rs", &format!("{real}\n{kept}"))]);
    let found: Vec<String> = real_data::findings(&tree)
        .into_iter()
        .map(|(_, f)| f.id)
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
}

// Verifies: VER-021.
#[test]
fn a_listed_value_that_is_gone_fails() {
    let list = BTreeSet::from(["gone".to_owned()]);
    let wrong = against_list("VER-021", "list", Vec::new(), &list);
    assert_eq!(ids(&wrong), ["gone"]);
}

// Verifies: VER-005.
#[test]
fn a_code_without_a_test_fails() {
    let register = r#"{"module":"pin","errors":[
        {"code":"WLT-9001","reason":"BY_NUMBER"},{"code":"WLT-9002","reason":"BY_NAME"},
        {"code":"WLT-9003","reason":"NEVER"},{"code":"WLT-9004","reason":"COMMENTED"}]}"#;
    let tree = tree(&[
        ("wallet/errors/pin.json", register),
        (
            "wallet/guard/pin/tests/t.rs",
            "a(\"WLT-9001\"); E::ByName;\n// WLT-9004\nE::NeverMore;",
        ),
        ("wallet/guard/pin/src/lib.rs", "E::Never"),
    ]);
    let keys: Vec<String> = error_codes::findings(&tree)
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert_eq!(keys, ["pin WLT-9003", "pin WLT-9004"]);
}

// Verifies: VER-005.
#[test]
fn a_sample_counts_only_where_the_module_is_held_against_it() {
    let register = r#"{"module":"pots","errors":[{"code":"WLT-9001","reason":"FULL"}]}"#;
    let cases = r#"[{"name":"a full pot","operation":"Fill","refusal":{"code":"WLT-9001"}}]"#;
    let left = |test: &str| {
        let test_file = "wallet/backend/modules/pots/tests/server/suite.rs";
        let tree = tree(&[
            ("wallet/errors/pots.json", register),
            ("wallet/backend/modules/pots/cases.json", cases),
            (test_file, test),
        ]);
        error_codes::findings(&tree).len()
    };
    let run = "let found = pots::suite::run(&Real).await;";
    assert_eq!(left(run), 0);
    assert_eq!(left(&format!("\"a full pot\" => fill(),\n{run}")), 0);
    assert_eq!(left("assert!(true);"), 1);
    assert_eq!(left(&format!("\"Fill\",\n{run}")), 1);
    assert_eq!(left(&format!("\"a full pot: an answer\",\n{run}")), 1);
    assert_eq!(left(&format!("include_str!(\"gone.txt\");\n{run}")), 1);
}

// Verifies: VER-004.
#[test]
fn a_suite_that_depends_on_a_module_fails() {
    let manifest = "[dependencies]\nproofs = { path = \"../../../proofs\" }\nserde = \"1\"\n\
        [dev-dependencies]\nledger = { path = \"../../../backend/modules/ledger\" }\n\
        [target.'cfg(unix)'.dependencies]\nmovement = { workspace = true }\n";
    let found = suites::findings(&tree(&[("wallet/test/model/Cargo.toml", manifest)]));
    assert_eq!(ids(&found), ["ledger", "movement"]);
}

// Verifies: VER-124.
#[test]
fn a_check_of_the_engine_that_imports_it_fails() {
    let manifest = "[dev-dependencies]\nbook = { package = \"ledger\", version = \"1\" }\n\
        kit-ids = { path = \"../../backend/kit/ids\" }\n";
    for path in [
        "wallet/watch/verify/Cargo.toml",
        "wallet/guard/guard/Cargo.toml",
    ] {
        assert_eq!(ids(&suites::findings(&tree(&[(path, manifest)]))), ["book"]);
    }
}

const REGISTER: &str = "wallet/test/suites/quarantine.json";

/// The findings for one quarantined test that names `id`, entered on `day`, judged on
/// 2026-12-26.
fn judged(id: &str, day: &str, issue: &str) -> Vec<String> {
    let test = format!("// Verifies: {id}.\n#[test]\n#[ignore]\nfn flaky() {{}}\n");
    let register = format!(
        "{{\"quarantined\":[{{\"file\":\"wallet/a/tests/t.rs\",\"test\":\"flaky\",\
         \"issue\":\"{issue}\",\"day\":\"{day}\"}}]}}"
    );
    let tree = tree(&[("wallet/a/tests/t.rs", &test), (REGISTER, &register)]);
    let today = quarantine::day_number("2026-12-26").unwrap();
    quarantine::findings(&tree, today)
        .into_iter()
        .map(|f| f.check.to_owned())
        .collect()
}

// Verifies: VER-131.
// Example: VER-131/a.
#[test]
fn quarantine_ends_after_seven_days_and_needs_an_issue() {
    assert_eq!(quarantine::day_number("2000-01-02"), Some(10_958));
    assert_eq!(quarantine::day_number("2024-03-01"), Some(19_783));
    assert_eq!(judged("UIX-001", "2026-12-19", "#1").len(), 0);
    assert_eq!(judged("UIX-001", "2026-12-18", "#1"), ["VER-132"]);
    assert_eq!(judged("UIX-001", "2026-12-27", "#1"), ["VER-132"]);
    assert_eq!(judged("UIX-001", "2026-12-26", ""), ["VER-132"]);
    let off = tree(&[("wallet/a/tests/t.rs", "#[ignore = \"x\"]\nfn quiet() {}\n")]);
    assert_eq!(ids(&quarantine::findings(&off, 0)), ["quiet"]);
}

// Verifies: VER-132.
// Example: VER-132/a.
#[test]
fn a_test_of_money_identity_or_access_is_not_accepted() {
    for id in ["MOV-011", "IDN-001", "ARC-001"] {
        assert_eq!(judged(id, "2026-12-26", "#1"), ["VER-132"], "{id}");
    }
}

// Verifies: DLV-005.
#[test]
fn a_removed_renumbered_or_retyped_field_leaves_the_picture() {
    let base = "syntax = \"proto3\"; package p.v1; message M { string a = 1; oneof k { int32 b = 2; } \
        reserved 3; } enum E { E_X = 0; } service S { rpc Get(M) returns (M) { option (o) = { a: \"}\" }; } }";
    let old = interfaces::picture(base).unwrap();
    for (from, to) in [
        ("string a = 1;", ""),
        ("string a = 1;", "bytes a = 1;"),
        ("int32 b = 2;", "int32 b = 4;"),
        ("E_X = 0;", "E_Y = 0;"),
        ("rpc Get(M)", "rpc Put(M)"),
    ] {
        let new = interfaces::picture(&base.replace(from, to)).unwrap();
        assert!(old.difference(&new).next().is_some(), "{from} -> {to}");
    }
    let grown = interfaces::picture(&base.replace("reserved 3;", "bool c = 5;")).unwrap();
    assert!(old.is_subset(&grown) && grown.len() == old.len() + 1);
    assert!(interfaces::picture("group G { }").is_err());
}

// Verifies: BRC-005.
#[test]
fn a_register_that_changes_without_its_row_fails() {
    let at = |register: &str, row: &str| {
        let breach = format!("| `engine` | {row} |\n");
        abilities::now(&tree(&[
            ("wallet/registers/parts/engine.crates", register),
            ("wallet/docs/breach-analysis.md", &breach),
        ]))
    };
    let stored = at("a\n", "little");
    assert_eq!(abilities::findings(&at("a\n", "little"), &stored).len(), 0);
    let silent = at("a\nnet\n", "little");
    assert_eq!(abilities::findings(&silent, &stored).len(), 1);
    // Storing does not accept it either.
    assert_eq!(abilities::accepted(&silent, &stored), stored);
    let told = at("a\nnet\n", "more");
    assert_eq!(abilities::accepted(&told, &stored), told);
}

/// Runs a copy of the run script with a limit of one second.
fn run(suite: &str, seconds: &str) -> Option<i32> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("run-{suite}-{seconds}"));
    std::fs::create_dir_all(&folder).unwrap();
    let suites = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../test/suites");
    std::fs::copy(suites.join("run.sh"), folder.join("run.sh")).unwrap();
    std::fs::write(folder.join("limits.txt"), "quick 1\n").unwrap();
    #[expect(
        clippy::disallowed_types,
        reason = "a test of a script of the repository"
    )]
    let status = std::process::Command::new("bash")
        .arg(folder.join("run.sh"))
        .args([suite, "sleep", seconds])
        .status();
    status.unwrap().code()
}

// Verifies: VER-133.
#[test]
fn a_suite_past_its_limit_fails() {
    assert_eq!(run("quick", "0"), Some(0));
    assert_eq!(run("quick", "3"), Some(124));
    assert_eq!(run("unknown", "0"), Some(2));
}

// Verifies: VER-133.
#[test]
fn the_limits_are_those_of_the_document() {
    let suites = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../test/suites");
    let limits = std::fs::read_to_string(suites.join("limits.txt")).unwrap();
    let said: Vec<&str> = limits.lines().filter(|l| !l.starts_with('#')).collect();
    let [night, week, release] = [8 * 3600, 24 * 3600, 7 * 24 * 3600];
    let documented = [
        format!("check {}", 10 * 60),
        format!("breach {}", 20 * 60),
        format!("e2e {}", 30 * 60),
        format!("night {night}"),
        format!("week {week}"),
        format!("release {release}"),
    ];
    assert_eq!(said, documented);
}
