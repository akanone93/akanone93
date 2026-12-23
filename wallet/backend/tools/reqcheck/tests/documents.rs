// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Faulty samples of the documents are refused and good ones accepted.

#![allow(clippy::unwrap_used)]

mod common;

use std::fmt::Write as _;

use common::{has, judge, row, tree};

const LEDGER: &str = "wallet/docs/modules/ledger.md";
const NONE: &str = "<testsuites/>";

fn sample(text: &str) -> Vec<reqcheck::checks::Finding> {
    judge(&tree(&[("wallet/docs/sample.md", text)]), NONE, false)
}

/// A module file with every section in order.
fn module(requirements: &str, extra: &str) -> String {
    let sections = [
        "Scope",
        "Data",
        "States",
        "Requirements",
        "Operations",
        "Events",
        "Errors",
        "Settings",
        "Permissions",
        "App pages",
        "Portal pages",
        "Acceptance examples",
        "Decisions taken here",
    ];
    let mut text = "# Ledger\n\n| | |\n|---|---|\n| Module | `ledger` |\n".to_owned();
    for (number, name) in (1..).zip(sections) {
        let _ = write!(text, "\n## {number}. {name}\n\n");
        match name {
            "Requirements" => text.push_str(requirements),
            "Operations" => text.push_str(extra),
            _ => text.push_str("None.\n"),
        }
    }
    text
}

// Verifies: VER-011
#[test]
fn a_good_module_file_has_no_finding() {
    let text = module(&row("LED-001", "U, P", "High", "SPEC"), "None.\n");
    let found = judge(&tree(&[(LEDGER, &text)]), NONE, false);
    assert!(found.is_empty(), "{found:?}");
}

// Verifies: VER-011
#[test]
fn a_repeated_unknown_or_misplaced_id_is_refused() {
    let twice = row("LED-001", "U", "Low", "SPEC") + "\n" + &row("LED-001", "U", "Low", "SPEC");
    assert!(has(&sample(&twice), "RC-01", "LED-001"));
    let unknown = sample(&row("ZZZ-001", "U", "Low", "SPEC"));
    assert!(has(&unknown, "RC-01", "ZZZ-001"));
    let misplaced = sample(&row("LED-002", "U", "Low", "SPEC"));
    assert!(has(&misplaced, "RC-01", "LED-002"));
}

// Verifies: VER-011
#[test]
fn a_row_with_wrong_values_or_columns_is_refused() {
    for text in [
        row("LED-001", "X", "Low", "SPEC"),
        row("LED-001", "U", "Grave", "SPEC"),
        row("LED-001", "U", "Low", "READY"),
        row("LED-001", "U", "Low", "SPEC").replace("**MUST**", "must"),
        row("LED-001", "U", "Low", "SPEC").replace("| Low |", "|"),
    ] {
        assert!(has(&sample(&text), "RC-02", "LED-001"), "{text}");
    }
}

// Verifies: VER-002
#[test]
fn an_example_outside_the_file_of_its_row_is_refused() {
    let found =
        sample("| ID | Given | When | Then |\n|---|---|---|---|\n| `LED-001/a` | a | b | c |\n");
    assert!(has(&found, "RC-05", "LED-001/a"));
}

// Verifies: VER-011
#[test]
fn a_name_without_definition_or_with_two_is_refused() {
    let used =
        sample("See `ledger.GetThing`, `ledger.maxThing`, `wallet.ledger.view` and `WLT-1001`.\n");
    for name in [
        "ledger.GetThing",
        "ledger.maxThing",
        "wallet.ledger.view",
        "WLT-1001",
    ] {
        assert!(has(&used, "RC-07", name), "{name}");
    }
    let table = "| Operation | Caller | Purpose | Approval |\n|---|---|---|---|\n\
        | `ledger.GetThing`, `SetThing` | `system` | x | `none` |\n";
    let defined = sample(&format!("{table}\nSee `ledger.SetThing`.\n"));
    assert!(!defined.iter().any(|f| f.check == "RC-07"), "{defined:?}");
    let twice = sample(&format!("{table}\ntext\n\n{table}"));
    assert!(has(&twice, "RC-07", "ledger.SetThing"));
}

// Verifies: VER-011
#[test]
fn a_name_of_the_code_that_no_module_file_has_is_refused() {
    let proto = "service LedgerService {\n  rpc Invent(A) returns (B);\n}\n";
    let source = "const CODE: &str = \"WLT-9999\";\n";
    let found = judge(
        &tree(&[
            ("wallet/proto/l.proto", proto),
            ("wallet/backend/kit/x/src/e.rs", source),
        ]),
        NONE,
        false,
    );
    assert!(has(&found, "RC-08", "ledger.Invent"));
    assert!(has(&found, "RC-08", "WLT-9999"));
}

// Verifies: VER-011
#[test]
fn a_link_to_a_missing_file_or_heading_is_refused() {
    let found = sample("[a](gone.md) [b](module-map.md#gone) [c](#here)\n\n## Here\n");
    assert!(has(&found, "RC-09", "gone.md"));
    assert!(has(&found, "RC-09", "module-map.md#gone"));
    assert!(!has(&found, "RC-09", "#here"));
}

// Verifies: VER-011
#[test]
fn a_module_file_with_wrong_sections_or_columns_is_refused() {
    let wrong = "| Operation | Who |\n|---|---|\n| x | y |\n";
    let found = judge(&tree(&[(LEDGER, &module("None.\n", wrong))]), NONE, false);
    assert!(has(&found, "RC-10", "Operations"));
    let short = module("None.\n", "None.\n").replace("## 3. States", "## 3. Other");
    let found = judge(&tree(&[(LEDGER, &short)]), NONE, false);
    assert!(has(&found, "RC-10", "Other"));
}

// Verifies: VER-011
#[test]
fn an_excluded_word_is_refused_and_a_longer_word_is_not() {
    let found = sample("Each tenant has a blacklist; administration and `admin` are fine.\n");
    assert!(has(&found, "RC-16", "tenant"));
    assert!(has(&found, "RC-16", "blacklist"));
    assert!(!has(&found, "RC-16", "admin"));
}
