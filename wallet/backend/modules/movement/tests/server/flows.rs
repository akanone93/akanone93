// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that succeed, and repeats of them.

use kit_contract::EntityRef;
use kit_db::Cause;
use kit_ids::{Instant, PartyId};
use movement::{Fault, MovementState, QUERIES};
use wallets::{
    Evidence, Opening, Proposed, WalletHolderRight, WalletKind, WalletPurpose, WalletSigning,
};

use crate::world::{Person, World, code, etb, key, money};

// Verifies: MOV-004, MOV-010, MOV-015, MOV-070, MOV-110 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_transfer_posts_exactly_what_was_approved() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 10_000).await.unwrap();
    // The fee of 500 and 15 % tax on it.
    assert_eq!(quote.total, money(10_575));
    assert_eq!(quote.received, money(10_000));
    // A quote reserves nothing and counts nothing (MOV-004).
    assert_eq!(world.count("pricing.reservations"), "0");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    let done = world.submit(&alice, &quote, key(1), false).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(done.total, Some(money(10_575)));
    assert_eq!(world.available(alice.wallet).await, 89_425);
    assert_eq!(world.available(bob.wallet).await, 10_000);
    let credit = |account| {
        let question = format!(
            "SELECT sum(amount) FROM ledger.line WHERE side = 'credit' AND account_id = '{}'",
            uuid(account)
        );
        world.db.ask(&question).trim().to_owned()
    };
    assert_eq!(credit(world.accounts[0]), "500");
    assert_eq!(credit(world.accounts[1]), "75");
    let history = world
        .db
        .ask("SELECT string_agg(to_state, ' ' ORDER BY seq) FROM movement.transition");
    assert_eq!(history.trim(), "received checking authorised completed");
    // The cause of the authorisation names the proof (MOV-110).
    let proven = world.db.ask(
        "SELECT count(*) FROM movement.movement AS m JOIN kit.causes AS c ON c.id = m.cause_id \
         WHERE c.proof_class = 'person' AND c.proof_hash = m.approval_hash",
    );
    assert_eq!(proven.trim(), "1");
    // So does the history of the booking itself, which the provider of balances has made.
    let booked = world.db.ask(
        "SELECT c.op FROM ledger.journal AS j JOIN kit.causes AS c ON c.id = j.cause_id \
         JOIN movement.movement AS m ON m.id = j.movement_id \
         WHERE c.proof_class = 'person' AND c.proof_hash = m.approval_hash",
    );
    assert_eq!(booked.trim(), "wallet.Post");
    world.consistent();
}

fn uuid(account: kit_ids::LedgerAccountId) -> String {
    format!("{:032x}", u128::from_be_bytes(account.to_bytes()))
}

// Verifies: MOV-001 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_transfer_to_an_own_wallet_has_no_charge() {
    let world = World::new().await;
    let alice = world.person(1_000).await;
    let pot = world
        .wallet(alice.party, wallets::WalletPurpose::Extra)
        .await;
    let done = world.pay(&alice, pot, 400).await;
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(done.charges, Vec::new());
    assert_eq!(world.available(pot).await, 400);
    assert_eq!(world.available(alice.wallet).await, 600);
    world.consistent();
}

// Verifies: MOV-011. Example: MOV-011/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_same_key_answers_the_first_movement_for_ever() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let first = world.submit(&alice, &quote, key(7), false).await.unwrap();
    let days_200 = 200 * 86_400_000;
    let after =
        kit_ids::Instant::from_unix_millis(first.created_at.unix_millis() + days_200).unwrap();
    world.clock.set(after);
    let again = world.submit(&alice, &quote, key(7), false).await.unwrap();
    assert_eq!(again.movement_id, first.movement_id);
    assert_eq!(again.state, MovementState::Completed);
    assert_eq!(world.count("movement.movement"), "1");
    assert_eq!(world.available(bob.wallet).await, 1_000);
    // Other content under the same key is refused.
    let other = world.submit(&alice, &quote, key(7), true).await;
    assert!(
        matches!(
            other,
            Err(Fault::General(kit_errors::GeneralError::KeyReused))
        ),
        "{other:?}"
    );
    world.consistent();
}

// Verifies: MOV-011, MOV-060 (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_same_request_at_once_moves_money_once() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    for round in 0..5 {
        let quote = world
            .quote(&alice, bob.wallet, 1_000 + round)
            .await
            .unwrap();
        let of_key = key(100 + u32::try_from(round).unwrap());
        let (a, b, c) = tokio::join!(
            world.submit(&alice, &quote, of_key.clone(), false),
            world.submit(&alice, &quote, of_key.clone(), false),
            world.submit(&alice, &quote, of_key.clone(), false),
        );
        let (a, b, c) = (a.unwrap(), b.unwrap(), c.unwrap());
        assert_eq!(a.movement_id, b.movement_id);
        assert_eq!(a.movement_id, c.movement_id);
    }
    assert_eq!(world.count("movement.movement"), "5");
    assert_eq!(world.available(bob.wallet).await, 5_010);
    world.consistent();
}

// Verifies: MOV-015, MOV-060, MOV-061 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_booking_that_cannot_be_made_waits_and_counts_from_the_day_of_its_creation() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    // The business date of the creation is ahead of the day that is open in the ledger.
    world.clock.set(instant("2026-03-11T09:00:00.000Z"));
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let waiting = world.submit(&alice, &quote, key(1), false).await;
    assert!(matches!(waiting, Err(Fault::Unsettled(..))), "{waiting:?}");
    let state = world.db.ask("SELECT state FROM movement.movement");
    assert_eq!(state.trim(), "received");
    assert_eq!(world.count("pricing.reservations"), "0");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    world.turn_day("2026-03-12").await;
    let context = &mut world.context();
    let done = world.engine.resume(context, i64::MAX / 2, 10).await;
    assert_eq!(done.unwrap(), 1);
    let days = world.db.ask(
        "SELECT j.value_date || ' ' || j.business_date FROM ledger.journal AS j \
         JOIN movement.movement AS m ON m.id = j.movement_id",
    );
    assert_eq!(days.trim(), "2026-03-11 2026-03-12");
    assert_eq!(world.available(bob.wallet).await, 1_000);
    world.consistent();
}

/// A wallet of two holders, either of whom may pay, with this much money, as `first` pays.
async fn joint(world: &World, first: &Person, second: PartyId, units: i64) -> Person {
    let nth = world.next();
    let opening = Opening {
        key: key(2_000_000 + nth),
        kind: WalletKind::Customer,
        purpose: WalletPurpose::Joint,
        currency: etb(),
        owner: EntityRef::parse(&first.party.to_string()).unwrap(),
        signing: Some(WalletSigning::AnyOne),
        holders: vec![Proposed {
            party_id: second,
            right: WalletHolderRight::JointHolder,
            relation_id: None,
        }],
        evidence: Evidence {
            class: code("confirmation"),
            hash: [7; 32],
            confirmed_by: Some(first.party),
        },
    };
    let wallet = world
        .context()
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            let wallet = world.wallets.open(tx, &opening).await?.wallet_id;
            world
                .wallets
                .answer_invitation(tx, wallet, second, true)
                .await?;
            Ok::<_, wallets::Fault>(wallet)
        })
        .await
        .unwrap();
    world.record(first.party, wallet, nth);
    world.fund(wallet, units).await;
    Person {
        wallet,
        ..first.clone()
    }
}

// Verifies: MOV-015, WAL-023 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_confirmation_of_a_holder_counts_only_in_the_call_that_carries_it() {
    let world = World::new().await;
    let (alice, bob) = (world.person(0).await, world.person(0).await);
    let other = PartyId::new(&*world.clock, &*world.random);
    let shared = joint(&world, &alice, other, 10_000).await;
    let done = world.pay(&shared, bob.wallet, 1_000).await;
    assert_eq!(done.state, MovementState::Completed);
    // The job that goes on after a stop holds no approval, so it hands on none.
    let quote = world.quote(&shared, bob.wallet, 2_000).await.unwrap();
    world.engine.stop_at(1);
    let stopped = world.submit(&shared, &quote, key(9), false).await;
    world.engine.stop_at(0);
    assert!(matches!(stopped, Err(Fault::Stopped)), "{stopped:?}");
    let context = &mut world.context();
    world
        .engine
        .resume(context, i64::MAX / 2, 10)
        .await
        .unwrap();
    let refused = world
        .db
        .ask("SELECT reason FROM movement.movement WHERE state = 'refused'");
    assert_eq!(refused.trim(), "WLT-1058");
    assert_eq!(world.available(bob.wallet).await, 1_000);
    world.consistent();
}

fn instant(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_query_fits_the_database_and_uses_an_index() {
    let world = World::new().await;
    let checked = kit_db::check_queries(&mut world.context(), QUERIES).await;
    assert_eq!(format!("{checked:?}"), "Ok([])");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let unused = kit_db::unused_files(folder, "queries", QUERIES).unwrap();
    assert_eq!(unused, Vec::<String>::new());
}
