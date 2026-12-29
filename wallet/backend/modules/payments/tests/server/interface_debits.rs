// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows that the samples of the five debit operations speak of.

use serde_json::json;

use crate::debits::{announce, confirm, reclaim, run, said};
use crate::interface::{case_id, case_uuid};
use crate::world::World;

pub(crate) const DEBITS: [&str; 5] = [
    "ListDebits",
    "AnswerDebitMandate",
    "BlockDebits",
    "AllowDebits",
    "ReclaimDebit",
];

/// `(the ID of a sample, the ID of this stage)` for one payee and, where the operation speaks
/// of them, an executed debit that was taken back and one whose time has passed.
pub(crate) async fn debits(world: &World, operation: &str) -> Vec<(String, String)> {
    let debit = said("x", "p1", "Power Company", 4_000, "2026-12-01");
    assert!(announce(world, debit).await);
    let one = |query: &str| world.db.ask(query);
    let payee = one("SELECT encode(payee_hash, 'hex') FROM payment.debit_payee");
    let mandate = one("SELECT mandate_id FROM payment.debit_payee");
    let mut names = vec![
        ("a".repeat(64), payee),
        (case_id("mnd", 1), mandate.clone()),
        (case_id("mnd", 2), mandate),
    ];
    if operation == "AnswerDebitMandate" {
        return names;
    }
    confirm(world, "Power Company", 90).await;
    run(world).await;
    if operation == "AllowDebits" {
        let blocked = "UPDATE payment.debit_payee SET state = 'blocked'";
        world.by_hand(blocked).unwrap();
    }
    let debit = one("SELECT id FROM payment.debit");
    // A second executed debit of the same payee, one month earlier: the rhythm allows it.
    let second = said("z", "p1", "Power Company", 4_000, "2027-01-01");
    assert!(announce(world, second).await);
    let past = "UPDATE payment.debit SET day = '2026-11-01' WHERE external_ref = 'z'";
    world.age("payment.debit", past);
    run(world).await;
    let second = one("SELECT id FROM payment.debit WHERE external_ref = 'z'");
    if operation == "ListDebits" {
        assert!(reclaim(world, &json!(debit)).await.is_ok());
    }
    if operation == "ReclaimDebit" {
        // Another payee: the rhythm of the first allows one debit a month.
        let old = said("y", "p2", "Water Board", 100, "2026-12-01");
        assert!(announce(world, old).await);
        confirm(world, "Water Board", 91).await;
        run(world).await;
        let old = one("SELECT id FROM payment.debit WHERE external_ref = 'y'");
        let passed =
            format!("UPDATE payment.debit SET reclaim_until = '2026-11-01' WHERE id = '{old}'");
        world.age("payment.debit", &passed);
        names.push((case_uuid("d3"), old));
    }
    // The samples speak of the next day, and the list has one debit.
    let next = "UPDATE payment.debit SET day = '2026-12-02' WHERE external_ref IN ('x', 'z')";
    world.age("payment.debit", next);
    if operation == "ListDebits" {
        world.age(
            "payment.debit",
            "DELETE FROM payment.debit WHERE external_ref = 'z'",
        );
    }
    names.push((case_uuid("d1"), debit.clone()));
    names.push((case_uuid("d2"), second));
    names
}
