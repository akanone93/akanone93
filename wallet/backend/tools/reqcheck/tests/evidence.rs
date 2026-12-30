// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A row counts as proven only by a test of this commit, or by a review.

#![allow(clippy::unwrap_used)]

mod common;

use common::{has, judge, row, tree};
use reqcheck::evidence::Evidence;
use reqcheck::tree::Tree;

const LEDGER: &str = "wallet/docs/modules/ledger.md";
const TEST: &str = "wallet/backend/modules/ledger/tests/db_post.rs";
const REVIEW: &str = "wallet/test/reviews/w1-01-1.json";

fn xml(commit: &str, outcome: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><testsuites commit=\"{commit}\"><testsuite>\
         <testcase classname=\"ledger::db_post\" name=\"posts\">{outcome}</testcase>\
         </testsuite></testsuites>"
    )
}

/// A `DONE` row with one database test.
fn done(codes: &str, risk: &str, naming: &str) -> Tree {
    let doc = row("LED-001", codes, risk, "DONE");
    let test = format!("// {naming}\n#[test]\nfn posts() {{}}\n");
    tree(&[
        (LEDGER, &doc),
        (TEST, &test),
        (
            "wallet/backend/modules/ledger/Cargo.toml",
            "name = \"ledger\"\n",
        ),
    ])
}

fn gate(tree: &Tree, results: &str) -> Vec<(&'static str, String)> {
    let found = judge(tree, results, false);
    let found = found.into_iter().filter(|f| f.check != "RC-10");
    found.map(|f| (f.check, f.id)).collect()
}

// Verifies: VER-001, VER-012
#[test]
fn a_passed_test_of_this_commit_proves_its_code() {
    let tree = done("I", "Low", "Verifies: LED-001");
    assert_eq!(gate(&tree, &xml("now", "")), []);
}

// Example: VER-010/a
#[test]
fn ver_010_a_results_of_another_commit_count_as_missing() {
    let tree = done("I", "Low", "Verifies: LED-001");
    for results in [xml("yesterday", ""), "<testsuites/>".to_owned()] {
        assert!(has(&judge(&tree, &results, false), "RC-04", "LED-001"));
    }
}

// Example: VER-012/a
#[test]
fn ver_012_a_a_skipped_integration_test_does_not_prove_the_code() {
    let tree = done("P, I", "Low", "Verifies: LED-001");
    let found = judge(&tree, &xml("now", "<skipped/>"), false);
    let named = found
        .iter()
        .any(|f| f.check == "RC-04" && f.reason.contains("code I"));
    assert!(named, "{found:?}");
}

// Verifies: VER-012
#[test]
fn failed_repeated_and_ignored_tests_do_not_prove() {
    let tree = done("I", "Low", "Verifies: LED-001");
    assert!(has(
        &judge(&tree, &xml("now", "<failure/>"), false),
        "RC-03",
        "LED-001"
    ));
    assert!(has(
        &judge(&tree, &xml("now", "<flakyFailure/>"), false),
        "RC-04",
        "LED-001"
    ));
    let mut ignored = done("I", "Low", "Verifies: LED-001");
    let source = "// Verifies: LED-001\n#[test]\n#[ignore]\nfn posts() {}\n";
    ignored.files.insert(TEST.into(), source.into());
    assert!(has(
        &judge(&ignored, &xml("now", ""), false),
        "RC-04",
        "LED-001"
    ));
}

// Verifies: VER-002
#[test]
fn an_example_of_a_done_row_needs_its_own_test() {
    let mut tree = done("I", "Low", "Verifies: LED-001");
    let doc = row("LED-001", "I", "Low", "DONE")
        + "\n| ID | Given | When | Then |\n|---|---|---|---|\n| `LED-001/a` | a | b | c |\n";
    tree.files.insert(LEDGER.into(), doc);
    assert!(has(
        &judge(&tree, &xml("now", ""), false),
        "RC-05",
        "LED-001/a"
    ));
    let source = "// Example: LED-001/a\n#[test]\nfn posts() {}\n";
    tree.files.insert(TEST.into(), source.into());
    assert_eq!(gate(&tree, &xml("now", "")), []);
}

// Verifies: VER-002
#[test]
fn a_test_that_names_an_unknown_or_withdrawn_id_is_refused() {
    let tree = done("I", "Low", "Verifies: LED-001, LED-999");
    assert!(has(
        &judge(&tree, &xml("now", ""), false),
        "RC-06",
        "LED-999"
    ));
    let mut tree = done("I", "Low", "Verifies: LED-001");
    let doc = row("LED-001", "I", "Low", "WITHDRAWN");
    tree.files.insert(LEDGER.into(), doc);
    assert!(has(
        &judge(&tree, &xml("now", ""), false),
        "RC-06",
        "LED-001"
    ));
}

fn record(session: &str, state: &str) -> String {
    format!(
        "{{\"commit\":\"c\",\"session\":\"{session}\",\"requirements\":[\"LED-001\"],\
         \"findings\":[{{\"state\":\"{state}\"}}]}}"
    )
}

/// A note of a step with every field and section.
fn complete_note() -> String {
    let fields = "| State | `complete` |\n| Side | N |\n| Author sessions | author |\n";
    let sections = [
        "Built",
        "Proven",
        "Rows that stay `WIP`",
        "Rows of other steps that were touched",
        "Breach analysis",
        "Choices made while building",
        "For the next session",
        "Questions and requests",
    ];
    sections
        .iter()
        .fold(format!("# W1-01.1\n\n{fields}"), |note, s| {
            note + "\n## " + s + "\n\nnone\n"
        })
}

// Verifies: VER-013
#[test]
fn a_high_row_needs_a_review_of_a_separate_session_without_open_findings() {
    let mut tree = done("I", "High", "Verifies: LED-001");
    let results = xml("now", "");
    assert!(has(&judge(&tree, &results, false), "RC-12", "LED-001"));
    tree.files
        .insert("wallet/notes/w1-01-1.md".into(), complete_note());
    for bad in [record("author", "closed"), record("other", "open")] {
        tree.files.insert(REVIEW.into(), bad);
        assert!(has(&judge(&tree, &results, false), "RC-12", "LED-001"));
    }
    tree.files.insert(REVIEW.into(), record("other", "closed"));
    assert_eq!(gate(&tree, &results), []);
}

// Verifies: VER-013
#[test]
fn the_reviewing_session_can_stand_under_reviewer() {
    let mut tree = done("I", "High", "Verifies: LED-001");
    let results = xml("now", "");
    tree.files
        .insert("wallet/notes/w1-01-1.md".into(), complete_note());
    let record = |sessions: &str| {
        format!("{{\"commit\":\"c\",{sessions},\"requirements\":[\"LED-001\"],\"findings\":[]}}")
    };
    let under = "\"reviewer\":{\"session\":\"other\",\"side\":\"A\"}";
    tree.files.insert(REVIEW.into(), record(under));
    assert_eq!(gate(&tree, &results), []);
    for bad in [
        "\"reviewer\":{\"session\":\"author\"}",
        "\"reviewer\":{\"session\":\" \"}",
        "\"reviewer\":{\"side\":\"A\"}",
        "\"reviewer\":\"other\"",
        "\"session\":\"other\",\"reviewer\":{\"session\":\"author\"}",
        "\"session\":\"author\",\"reviewer\":{\"session\":\"other\"}",
    ] {
        tree.files.insert(REVIEW.into(), record(bad));
        let found = judge(&tree, &results, false);
        assert!(has(&found, "RC-12", "LED-001"), "{bad}");
    }
}

// Verifies: VER-011
#[test]
fn strict_refuses_open_rows_and_scenarios_without_a_test() {
    let scenarios = "| ID | What breaks |\n|---|---|\n| F-01 | a |\n| F-02 | b |\n";
    let tree = tree(&[
        ("wallet/docs/testing.md", scenarios),
        (LEDGER, &row("LED-001", "U", "Low", "WIP")),
        ("wallet/test/fault/a.rs", "// Verifies: F-01\nfn a() {}\n"),
    ]);
    let found = judge(&tree, "<testsuites/>", true);
    assert!(has(&found, "RC-03", "LED-001"));
    assert!(has(&found, "RC-15", "F-02"));
    assert!(!has(&found, "RC-15", "F-01"));
}

// Verifies: VER-010
#[test]
fn a_broken_result_or_record_cannot_be_read() {
    let broken = [("r.xml".to_owned(), "<testsuites>".to_owned())];
    assert!(Evidence::read(&Tree::default(), &broken, Some("now")).is_err());
    let bad = tree(&[(REVIEW, "{")]);
    assert!(Evidence::read(&bad, &[], Some("now")).is_err());
}

// Verifies: VER-011
#[test]
fn wrong_use_ends_with_exit_code_two() {
    let mut out = Vec::new();
    let args = ["judge".to_owned()];
    assert_eq!(
        reqcheck::cli::run(&args, std::path::Path::new("."), &mut out),
        2
    );
}
