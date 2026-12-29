// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The states of a movement in the database, against the documents.

use kit_testdb::TestDb;
use movement::MovementState;
use movement::definitions::DEFINITIONS;

const DOCUMENT: &str = include_str!("../../../../../docs/modules/movement.md");
const PROOFS: &str = include_str!("../../../../../docs/contracts/proofs.md");

pub(crate) fn migrations() -> Vec<kit_db::Migration> {
    [
        ledger::MIGRATIONS,
        pricing_limits::MIGRATIONS,
        wallets::MIGRATIONS,
        movement::MIGRATIONS,
    ]
    .concat()
}

/// The arrows of the diagram of §3 between two states.
pub(crate) fn arrows() -> Vec<(&'static str, &'static str)> {
    DOCUMENT
        .split("stateDiagram-v2")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| line.trim().split_once(" --> "))
        .filter(|(from, to)| *from != "[*]" && *to != "[*]")
        .collect()
}

// Verifies: MOV-016 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_permits_exactly_the_changes_of_the_diagram() {
    let db = TestDb::new(&migrations()).await;
    let arrows = arrows();
    assert_eq!(arrows.len(), 20);
    let states = MovementState::ALL;
    assert_eq!(states.len(), 12);
    let pairs: Vec<String> = states
        .iter()
        .flat_map(|from| states.iter().map(move |to| (from.code(), to.code())))
        .map(|(from, to)| format!("('{from}','{to}')"))
        .collect();
    let permitted = db.ask(&format!(
        "SELECT string_agg(f || '>' || t, ' ') FROM (VALUES {}) AS v(f, t) \
         WHERE movement.permitted(f, t)",
        pairs.join(",")
    ));
    let mut found: Vec<&str> = permitted.split_whitespace().collect();
    let mut wanted: Vec<String> = arrows.iter().map(|(f, t)| format!("{f}>{t}")).collect();
    found.sort_unstable();
    wanted.sort_unstable();
    assert_eq!(found, wanted);
}

/// The classes and the exit of a type as proofs.md §13.2 states them.
fn row(name: &str) -> (Vec<&'static str>, bool) {
    let table = PROOFS.split("### 13.2").nth(1).unwrap();
    let named = format!("`{name}`");
    let line = table
        .lines()
        .find(|line| line.starts_with('|') && line.split('|').nth(1).unwrap().contains(&named))
        .unwrap();
    let cells: Vec<&str> = line.split('|').collect();
    let first = cells[2].split(';').next().unwrap();
    let classes = first
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|word| *word != "rule" || first.starts_with(" `rule`"))
        .collect();
    (classes, cells[3].trim() != "—")
}

// Verifies: PRF-013.
#[test]
fn every_definition_has_the_class_and_the_exit_of_the_table() {
    for definition in DEFINITIONS {
        let (classes, exit) = row(definition.name);
        let own: Vec<&str> = definition.proof.iter().map(|class| class.code()).collect();
        assert!(!own.is_empty(), "{}", definition.name);
        assert_eq!(own, classes, "{}", definition.name);
        assert_eq!(definition.exit.is_some(), exit, "{}", definition.name);
    }
}

// Verifies: MOV-070 (P).
#[test]
fn every_journal_balances_for_all_amounts() {
    use ledger::LedgerSide;
    use movement::definitions::{Amount, Posting};
    let value = |amount, a: i64, f: i64, t: i64, m: i64| match amount {
        Amount::Amount | Amount::Received => a,
        Amount::Total => a + f + t,
        Amount::Fee => f,
        Amount::Tax => t,
        Amount::Margin | Amount::Discount => m,
        Amount::AmountLessMargin | Amount::AmountLessDiscount => a - m,
        Amount::Sum(_) => panic!("no delivered type has one"),
    };
    for definition in DEFINITIONS {
        for (a, f, t, m) in [(1, 0, 0, 0), (100_000, 500, 75, 30), (7, 3, 1, 7)] {
            // A fee taken apart has no amount besides the fee and its tax.
            let a = if definition.name == "fee" { 0 } else { a };
            for journal in [definition.postings, definition.reserve] {
                let sum = |side| -> i64 {
                    let own = journal.iter().filter(|line: &&Posting| line.side == side);
                    own.map(|line| value(line.amount, a, f, t, m)).sum()
                };
                assert_eq!(
                    sum(LedgerSide::Debit),
                    sum(LedgerSide::Credit),
                    "{}",
                    definition.name
                );
            }
        }
    }
}
