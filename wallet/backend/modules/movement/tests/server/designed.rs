// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every movement type of the documents is a checked definition with an example; the ones that
//! are not built are refused.

use std::collections::BTreeSet;

use ledger::LedgerSide::{self, Credit, Debit};
use movement::MovementError;
use movement::definitions::{DEFINITIONS, Flow, definition};
use movement::designed::{DESIGNED, Designed};

use crate::proofs::{quoted, refused, wallet};
use crate::world::World;

const DOCUMENT: &str = include_str!("../../../../../docs/modules/movement.md");
const PROOFS: &str = include_str!("../../../../../docs/contracts/proofs.md");

fn all() -> impl Iterator<Item = &'static Designed> {
    DESIGNED.iter().copied().flatten()
}

/// The rows of the tables of §15: the type, how it runs and its journals.
fn rows() -> Vec<(&'static str, &'static str, &'static str)> {
    let tables = DOCUMENT.split("\n## 15. Movement types").nth(1).unwrap();
    let tables = tables.split("\n## ").next().unwrap();
    let rows = tables.lines().filter(|line| line.starts_with("| `"));
    rows.map(|row| {
        let cells: Vec<&str> = row.split('|').collect();
        let name = cells[1].split('`').nth(1).unwrap();
        (name, cells[2].trim(), cells[4])
    })
    .collect()
}

// Verifies: MOV-072 (U).
#[test]
fn every_type_of_the_document_is_a_definition_and_no_other_one_is() {
    let rows = rows();
    let named: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!((rows.len(), named.len()), (63, 63));
    let own = DEFINITIONS.iter().map(|one| one.name);
    let own: BTreeSet<&str> = own.chain(all().map(|one| one.definition.name)).collect();
    assert_eq!(own, named);
    // Each way once, and one that is started is no designed one.
    let mut seen = BTreeSet::new();
    for one in all().map(|one| &one.definition) {
        assert!(seen.insert((one.name, one.way)), "{} {}", one.name, one.way);
        let whole = one.way.is_empty() || definition(one.name).is_none();
        assert!(whole || definition(one.name).is_some_and(|d| d.way.is_empty()));
        if one.way.is_empty() {
            assert!(definition(one.name).is_none(), "{}", one.name);
        }
    }
}

// Verifies: MOV-072 (U).
#[test]
fn every_designed_definition_passes_the_checks_with_its_example() {
    for one in all() {
        let (name, way) = (one.definition.name, one.definition.way);
        assert_eq!(one.load(), Ok(()), "{name} {way}");
        let sum = |side: LedgerSide| -> i64 {
            let own = one.example().iter().filter(|line| line.1 == side);
            own.map(|line| line.2).sum()
        };
        // Points and money each balance: `points_redeem` has both.
        assert_eq!(sum(Debit), sum(Credit), "{name} {way}");
    }
}

// Verifies: MOV-072, MOV-070 (U). A line left out or turned round is found in every type.
#[test]
fn a_wrong_line_in_any_designed_definition_is_refused() {
    for one in all().filter(|one| !one.definition.postings.is_empty()) {
        for at in 0..one.definition.postings.len() {
            let mut less = one.definition.postings.to_vec();
            less.remove(at);
            let mut turned = one.definition.postings.to_vec();
            turned[at].side = if turned[at].side == Debit {
                Credit
            } else {
                Debit
            };
            let mut other = one.definition.postings.to_vec();
            other[at].account = "9999";
            for postings in [less, turned, other] {
                let mut broken = *one;
                broken.definition.postings = postings.leak();
                assert!(broken.load().is_err(), "{} line {at}", one.definition.name);
            }
        }
    }
}

// Verifies: MOV-072 (U). Accounts and the flow are those of the document.
#[test]
fn accounts_and_flow_are_those_of_the_row() {
    for one in all() {
        let own = &one.definition;
        let (_, flow, journal) = *rows().iter().find(|row| row.0 == own.name).unwrap();
        let named = match own.flow {
            Flow::Internal => "internal",
            Flow::Outbound => "outbound",
            Flow::Inbound => "inbound",
            Flow::TwoStep => "two_step",
            Flow::Container => "container",
        };
        assert!(flow.contains(named), "{} is {flow}, not {named}", own.name);
        for line in own.postings {
            // Rows that say "as another type", "commission" or name the account in words.
            let elsewhere = match own.name {
                "account_transfer" => ["1200", "4000", "2500"].as_slice(),
                "debit_collect" => &["2200", "2300", "4000", "2500"],
                "card_withdrawal" => &["2000", "1110", "4000", "2500"],
                "cash_in" | "cash_out" | "commission_credit" => &["5000", "2110", "2500"],
                "chargeback" | "refund" => &["2000"],
                _ => &[],
            };
            assert!(
                journal.contains(line.account) || elsewhere.contains(&line.account),
                "{}: {} is not in{journal}",
                own.name,
                line.account
            );
        }
    }
}

// Verifies: MOV-072, MOV-110 (U). The proof classes and the exit are those of proofs.md §13.2.
#[test]
fn proof_and_exit_are_those_of_the_proofs() {
    let table = PROOFS.split("### 13.2").nth(1).unwrap();
    for one in all().map(|one| &one.definition) {
        let named = format!("`{}`", one.name);
        let rows = table.lines().filter(|line| line.starts_with('|'));
        let rows: Vec<&str> = rows
            .filter(|line| line.split('|').nth(1).unwrap().contains(&named))
            .collect();
        // Cash from a machine has two rows, one with a card and one with a code.
        let way = format!("with a {}", one.way);
        let row = match rows.as_slice() {
            [only] => only,
            several => several.iter().find(|line| line.contains(&way)).unwrap(),
        };
        let cells: Vec<&str> = row.split('|').collect();
        for class in one.proof {
            let word = format!("`{}`", class.code());
            assert!(cells[2].contains(&word), "{}: {word}", one.name);
        }
        if let Some(exit) = one.exit {
            assert!(cells[3].contains(&format!("`{exit}`")), "{}", one.name);
        } else if one.flow != Flow::Container {
            let free = cells[3].trim() == "—" || cells[3].contains("where outbound");
            assert!(free, "{} has no exit", one.name);
        }
    }
}

// Verifies: MOV-072 (U). The example of a reversal is the mirror of a transfer.
#[test]
fn a_reversal_mirrors_its_original() {
    let reversal = all().find(|one| one.definition.name == "reversal").unwrap();
    let transfer = definition("p2p_transfer").unwrap();
    let units = [100_575, 100_000, 500, 75];
    let mirror = transfer.postings.iter().zip(units).map(|(line, units)| {
        let side = if line.side == Debit { Credit } else { Debit };
        (line.account, side, units)
    });
    assert_eq!(reversal.example(), mirror.collect::<Vec<_>>());
}

// Verifies: MOV-072 (U). A designed type is refused at the quote, before anything is read.
#[tokio::test(flavor = "multi_thread")]
async fn no_designed_type_can_be_started() {
    let world = World::new().await;
    let (alice, bob) = (world.person(1_000_000).await, world.person(0).await);
    let names = all().map(|one| &one.definition);
    let names = names.filter(|one| definition(one.name).is_none());
    let names: BTreeSet<&str> = names.map(|one| one.name).collect();
    assert_eq!(names.len(), 38);
    for name in names {
        let asked = quoted(&world, &alice, (name, wallet(&bob)), 1_000, None).await;
        assert_eq!(refused(asked), MovementError::TypeNotAvailable, "{name}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM movement.quote"), "0");
}
