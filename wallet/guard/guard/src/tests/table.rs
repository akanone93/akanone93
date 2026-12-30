// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests of `table.rs`.

use proofs::{Closed as _, Exit, MovementType, ProofClass, Word as _};

use super::{Mode, line, needed};

/// The rows of `contracts/proofs.md` §13.2 that have an exit, written again by hand.
const EXITS: &[(&str, &str, &str)] = &[
    ("cash_out", "person", "cash"),
    ("cash_out", "code", "cash"),
    ("bank_transfer_out", "person", "bank"),
    ("bank_transfer_out", "company", "bank"),
    ("bank_transfer_out", "mandate", "bank"),
    ("account_transfer", "person", "bank"),
    ("float_withdrawal", "person", "bank"),
    ("instant_out", "person", "network"),
    ("instant_out", "company", "network"),
    ("instant_out", "mandate", "network"),
    ("network_debit", "mandate", "network"),
    ("network_debit", "debit", "network"),
    ("remit_out", "person", "abroad"),
    ("remit_out", "company", "abroad"),
    ("bill_payment", "mandate", "biller"),
    ("airtime_purchase", "person", "biller"),
    ("prepaid_purchase", "company", "biller"),
    ("bulk_payment", "company", "bank"),
    ("settlement_payout", "rule", "settlement"),
    ("bank_transfer_in", "person", "bank"),
    ("float_topup", "person", "bank"),
    ("card_payment", "card", "card"),
    ("card_withdrawal", "card", "card"),
    ("network_settlement", "staff", "settlement"),
    ("network_cost", "staff", "settlement"),
    ("income_withdrawal", "staff", "settlement"),
];

fn one(movement: &str, class: &str, exit: &str, mode: Mode) -> bool {
    let class = ProofClass::read(class).unwrap();
    let given: &[ProofClass] = if class == ProofClass::Rule {
        &[]
    } else {
        &[class]
    };
    let (movement, exit) = (
        MovementType::read(movement).unwrap(),
        Exit::read(exit).unwrap(),
    );
    needed((movement, exit, mode), class, given).is_some()
}

// Verifies: GRD-008.
#[test]
fn the_table_is_that_of_the_contract() {
    for (movement, class, exit) in EXITS {
        assert!(
            one(movement, class, exit, Mode::Native),
            "{movement} {class} {exit}"
        );
    }
    // Everything else with one class is refused: count what is allowed over all combinations.
    let mut allowed = 0;
    for movement in MovementType::ALL {
        for class in ProofClass::ALL {
            for exit in Exit::ALL {
                let (m, c, e) = (movement.write(), class.write(), exit.write());
                if one(&m, &c, &e, Mode::Native) {
                    allowed += 1;
                    assert_ne!(e, "wallet");
                    assert_ne!(e, "partner");
                }
            }
        }
    }
    // cash_out 2, three types of bank 9, instant_out 3, network_debit 2, remit_out 2, three
    // types of biller 9, bulk_payment 4, settlement_payout 1, two types from a bank 2, two of
    // cards 2, three of staff 3, and loan_disbursement 2: the word of the rule has no evidence
    // of its own, so the confirmation of the borrower is all that is given (§13.2).
    assert_eq!(allowed, 41);
}

// Verifies: GRD-008.
#[test]
fn two_words_are_needed_where_the_contract_asks_for_two() {
    use ProofClass::{Card, Origin, Person, Staff};
    let approval = (MovementType::OnlineApproval, Exit::Card, Mode::Native);
    assert!(needed(approval, Person, &[Person]).is_none());
    assert!(needed(approval, Card, &[Card]).is_none());
    assert!(needed(approval, Person, &[Person, Card]).is_some());
    let refund = (MovementType::Refund, Exit::Network, Mode::Native);
    assert!(needed(refund, Person, &[Person]).is_none());
    assert!(needed(refund, Person, &[Person, Origin]).is_some());
    assert!(needed(refund, Person, &[Person, Origin, Staff]).is_none());
    let loan = (MovementType::LoanDisbursement, Exit::Bank, Mode::Native);
    assert!(needed(loan, Person, &[]).is_none());
    assert!(needed(loan, Person, &[Person]).is_some());
    assert!(needed(loan, Person, &[Person, Staff]).is_some());
}

// Verifies: GRD-008, GRD-026.
#[test]
fn the_exit_wallet_is_open_in_connected_mode_only() {
    for movement in MovementType::ALL {
        for class in ProofClass::ALL {
            assert!(!one(
                &movement.write(),
                &class.write(),
                "wallet",
                Mode::Native
            ));
        }
        // Every movement of money has a class for its posting; an approval is none.
        let postings = ProofClass::ALL
            .iter()
            .any(|class| one(&movement.write(), &class.write(), "wallet", Mode::Connected));
        assert_eq!(
            postings || line(*movement).0.len() > 1 || {
                matches!(movement, MovementType::LoanDisbursement)
            },
            *movement != MovementType::OnlineApproval
        );
    }
    assert!(one("instant_in", "inbound", "wallet", Mode::Connected));
    assert!(!one("instant_in", "person", "wallet", Mode::Connected));
}
