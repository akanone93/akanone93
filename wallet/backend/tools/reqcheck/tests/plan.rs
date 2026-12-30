// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The plan, its state and the sides of its sessions.

#![allow(clippy::unwrap_used)]

mod common;

use common::{has, judge, row, tree};
use reqcheck::plan::{self, State, circle, expand, needs};
use reqcheck::tree::Tree;

const WAVE: &str = "wallet/docs/waves/w1.md";
const NONE: &str = "<testsuites/>";

/// Package `W1-01` of side A with the given steps.
fn wave(steps: &[&str]) -> String {
    let mut text = "## W1-01 Ledger\n\n- **Side:** A\n".to_owned();
    for (number, body) in (1..).zip(steps) {
        text = text + "\n### W1-01." + &number.to_string() + " Step\n\n" + body;
    }
    text
}

fn note(side: &str, author: &str, reviewer: &str, state: &str) -> String {
    format!(
        "# Note\n\n| State | `{state}` |\n| Side | {side} |\n\
         | Author sessions | {author} |\n| Reviewer session | {reviewer} |\n"
    )
}

// Verifies: DLV-002
// Example: DLV-002/a
#[test]
fn a_circle_of_needs_is_found_and_printed() {
    let text = wave(&["- **After:** W1-01.2\n", "- **After:** W1-01.1\n"]);
    let tree = tree(&[(WAVE, &text)]);
    let plan = plan::read(&tree);
    let path = circle(&needs(&plan)).unwrap();
    assert_eq!(path, ["W1-01.1", "W1-01.2", "W1-01.1"]);
    assert!(has(&judge(&tree, NONE, false), "RC-11", "W1-01.1"));
}

fn states(tree: &Tree, branches: &[&str]) -> Vec<State> {
    let branches: Vec<String> = branches.iter().map(|b| (*b).to_owned()).collect();
    let mut out = Vec::new();
    plan::report(&mut out, tree, &plan::read(tree), &branches).unwrap();
    let text = String::from_utf8(out).unwrap();
    text.lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(id, _)| id.starts_with('W'))
        .map(|(_, state)| match state {
            "finished" => State::Finished,
            "free" => State::Free,
            s if s.starts_with("claimed") => State::Claimed(s.to_owned()),
            s => State::Waiting(s.to_owned()),
        })
        .collect()
}

// Verifies: DLV-003, DLV-021
// Example: DLV-003/a
#[test]
fn a_step_is_finished_claimed_or_waiting_for_what_it_needs() {
    let text = wave(&["", "- **After:** W1-01.1\n", "- **After:** W1-01.2\n"]);
    let done = note("A", "one", "two", "complete");
    let tree = tree(&[(WAVE, &text), ("wallet/notes/w1-01-1.md", &done)]);
    let found = states(&tree, &["origin/feat/w1-01-2"]);
    assert_eq!(found.first(), Some(&State::Finished));
    assert!(matches!(found.get(1), Some(State::Claimed(_))));
    let waits = State::Waiting("waiting for W1-01.2".to_owned());
    assert_eq!(found.get(2), Some(&waits));
}

// Verifies: VER-123, DLV-011
// Example: VER-123/a
#[test]
fn a_session_on_two_sides_is_refused_and_named() {
    let first = note("A", "session one", "session two", "complete");
    let second = note("W", "session three", "session one", "in review");
    let tree = tree(&[
        ("wallet/notes/w1-01-1.md", &first),
        ("wallet/notes/w1-10-1.md", &second),
    ]);
    let found = judge(&tree, NONE, false);
    let clash = found.iter().find(|f| f.id == "session one").unwrap();
    assert!(clash.reason.contains("side A") && clash.reason.contains("side W"));
}

// Verifies: DLV-001
#[test]
fn a_range_stands_for_each_of_its_numbers() {
    assert_eq!(
        expand("`LED-001…003`, `ARC-029` — 4 rows"),
        ["LED-001", "LED-002", "LED-003", "ARC-029"]
    );
}

// Verifies: DLV-014
#[test]
fn a_merged_package_leaves_no_row_open() {
    let text = wave(&["- **Requirements:** `LED-001`\n"]);
    let done = note("A", "one", "two", "complete");
    let rows = row("LED-001", "U", "Low", "WIP");
    let tree = tree(&[
        (WAVE, &text),
        ("wallet/notes/w1-01-1.md", &done),
        ("wallet/docs/modules/ledger.md", &rows),
    ]);
    let found = judge(&tree, NONE, false);
    assert!(
        found
            .iter()
            .any(|f| f.id == "LED-001" && f.reason.contains("DONE"))
    );
}
