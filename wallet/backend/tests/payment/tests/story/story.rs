// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The story: two new customers, a phone each, a wallet each, and one payment from the first
//! to the second. The lines that begin with `>` are what `make wallet-first-payment` shows.

use movement::MovementState;

use crate::customer::Customer;
use crate::world::{FEE, World};

const AMOUNT: i64 = 10_000;

fn told(line: &str) {
    println!("> {line}");
}

fn money(units: i64) -> String {
    format!("ETB {}.{:02}", units / 100, units % 100)
}

// Verifies: MOV-010, MOV-015, MOV-051, PRF-004, PRF-007, PRF-015, LED-001 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_first_complete_payment() {
    let world = World::new(1_000_000).await;
    let alice = Customer::join(&world, "Alpha", "739214").await;
    told("Alpha joined: phone registered, first PIN set, signed in, wallet opened");
    let bob = Customer::join(&world, "Beta", "582937").await;
    told("Beta joined the same way");
    alice.fund(&world, 100_000).await;
    told(&format!("Staff movement: {} to Alpha", money(100_000)));
    let quote = alice.quote(&world, &bob.number, AMOUNT).await.unwrap();
    let total = quote.total.minor_units();
    assert_eq!(total, AMOUNT + FEE + FEE * 15 / 100);
    told(&format!(
        "Quote: {} to Beta, fee and tax {}, total {}",
        money(AMOUNT),
        money(total - AMOUNT),
        money(total)
    ));
    assert_eq!(world.count("movement.movement"), 0);
    let evidence_before = world.count("identity.evidence");
    let ready = alice.approve(&world, &quote, alice.pin).await.unwrap();
    told("Alpha confirmed with the PIN and the key of the phone");
    let paid = alice.submit(&world, &ready).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    told(&format!("Payment completed, reference {}", paid.reference));

    assert_eq!(alice.available(&world).await, 100_000 - total);
    assert_eq!(bob.available(&world).await, AMOUNT);
    told(&format!(
        "Balances: Alpha {}, Beta {}",
        money(100_000 - total),
        money(AMOUNT)
    ));

    let (of_alice, of_bob) = (alice.history(&world).await, bob.history(&world).await);
    assert_eq!((of_alice.len(), of_bob.len()), (1, 1));
    assert_eq!(of_alice[0].movement_id, paid.movement_id);
    assert_eq!(of_bob[0].movement_id, paid.movement_id);
    assert_eq!(
        of_alice[0].total.map(kit_money::Money::minor_units),
        Some(total)
    );
    // The receiver does not learn what the payer paid.
    assert_eq!(of_bob[0].total, None);
    told("History: the payment stands once in each, without the fee for Beta");

    let sum = world.db.ask(
        "SELECT coalesce(sum(CASE side WHEN 'debit' THEN amount ELSE -amount END), 0) \
         FROM ledger.line",
    );
    assert_eq!(sum, "0");
    told("Ledger: debits and credits add to zero");

    assert_eq!(world.count("identity.evidence"), evidence_before + 1);
    let proven = world.db.ask(
        "SELECT count(*) FROM movement.movement AS m \
         JOIN kit.causes AS c ON c.id = m.cause_id \
         WHERE c.proof_class = 'person' AND c.proof_hash = m.approval_hash",
    );
    assert_eq!(proven, "1");
    told("Evidence: stored by identity, and the booking names its hash");

    // The same intention again: the same movement, and nothing moves.
    let again = alice.submit(&world, &ready).await.unwrap();
    assert_eq!(again.movement_id, paid.movement_id);
    assert_eq!(bob.available(&world).await, AMOUNT);
    world
        .assert_consistent(&[(&alice, 100_000), (&bob, 0)])
        .await;
    told("Sent again: the same movement, no money moved");
}
