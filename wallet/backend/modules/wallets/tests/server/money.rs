// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Balances, holds, postings and restrictions.

use kit_contract::UuidText;
use kit_db::{Cause, check_queries, unused_files};
use kit_ids::{Instant, StaffChangeId, StaffId, WalletId};
use wallets::{
    Fault, Place, Restriction, TwoStaff, WalletError, WalletHoldReason, WalletRestrictionSide,
    WalletRestrictionSource,
};

use crate::world::{World, intent, key, lines, money};

fn restriction(wallet: WalletId, nth: u32, source: WalletRestrictionSource) -> Restriction {
    Restriction {
        id: key(nth),
        wallet_id: wallet,
        source,
        side: WalletRestrictionSide::Outgoing,
        amount: None,
        reason_code: crate::world::code("check"),
        reason_class: crate::world::code("under_review"),
        order_ref: Some(crate::world::code("case-1")),
        ends_at: None,
        review_on: None,
        set_by: "stf_one".to_owned(),
    }
}

/// The review date is compared with the day of the database, so it is taken from there.
async fn restrict(world: &World, mut new: Restriction) -> Result<(), Fault> {
    let day = world.db.ask("SELECT current_date + 1");
    new.review_on = Some(day.trim().to_owned());
    world.run(async |w, tx| w.restrict(tx, &new).await).await
}

/// A main wallet with this much money, and the account it came from.
async fn funded(world: &World, nth: u32, units: i64) -> (WalletId, Place) {
    let opening = world.main(nth, world.party());
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    let bank = Place::Account(world.bank().await);
    let name = format!("fund{nth}");
    world
        .pay(&name, bank, Place::Wallet(wallet), units, &[])
        .await
        .unwrap();
    (wallet, bank)
}

fn restricted<T>(result: &Result<T, Fault>) -> bool {
    matches!(
        result,
        Err(Fault::Refused(WalletError::WalletRestricted { .. }))
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn every_query_fits_the_database_and_every_file_is_used() {
    let world = World::new().await;
    let all = [
        wallets::QUERIES,
        wallets::CONNECTED_QUERIES,
        wallets::BOTH_QUERIES,
    ]
    .concat();
    let checked = check_queries(&mut world.context(), &all).await;
    assert_eq!(checked, Ok(Vec::new()));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let unused = unused_files(folder, "queries", &all).unwrap();
    assert_eq!(unused, Vec::<String>::new());
}

// Verifies: WAL-023.
// Example: WAL-023/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_debits_at_once_only_the_covered_one_is_booked() {
    let world = World::new().await;
    let (wallet, bank) = funded(&world, 1, 300).await;
    let place = Place::Wallet(wallet);
    let (a, b) = tokio::join!(
        world.pay("a", place, bank, 200, &[]),
        world.pay("b", place, bank, 200, &[]),
    );
    assert_eq!(u8::from(a.is_ok()) + u8::from(b.is_ok()), 1);
    let lost = a.and(b).unwrap_err();
    assert!(matches!(lost, Fault::Ledger(_)), "{lost}");
    assert_eq!(world.available(wallet).await, 100);
}

// Verifies: WAL-030, WAL-031.
// Example: WAL-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_placed_before_a_block_is_captured_and_nothing_new_leaves() {
    let world = World::new().await;
    let (wallet, bank) = funded(&world, 1, 100).await;
    let place = Place::Wallet(wallet);
    let movement = world.movement();
    let end = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    let hold_intent = intent("card");
    let hold = world
        .run(async |w, tx| {
            let reason = WalletHoldReason::Card;
            w.place_hold(
                tx,
                &hold_intent,
                wallet,
                money(80),
                movement,
                reason,
                end,
                &[],
            )
            .await
        })
        .await
        .unwrap();
    let before = (intent("before"), world.posting(), lines(place, bank, 1));
    world
        .run(async |w, tx| {
            w.post(tx, &before.0, before.1.clone(), &before.2, &[])
                .await
        })
        .await
        .unwrap();
    restrict(
        &world,
        restriction(wallet, 1, WalletRestrictionSource::Staff),
    )
    .await
    .unwrap();
    assert!(restricted(&world.pay("after", place, bank, 10, &[]).await));
    let mut posting = world.posting();
    posting.movement_id = movement;
    let paid = lines(place, bank, 80);
    let capture = intent("capture");
    world
        .run(async |w, tx| {
            w.capture_hold(tx, &capture, hold, posting.clone(), &paid, true)
                .await
        })
        .await
        .unwrap();
    assert_eq!(world.available(wallet).await, 19);
}

// Verifies: WAL-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_and_a_payment_at_the_same_moment_come_one_after_the_other() {
    let world = World::new().await;
    let (wallet, bank) = funded(&world, 1, 100).await;
    let place = Place::Wallet(wallet);
    let waiting = "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock'";
    let paid = lines(place, bank, 10);
    let posting = world.posting();
    let day = world.db.ask("SELECT current_date + 1");
    let mut new = restriction(wallet, 1, WalletRestrictionSource::Staff);
    new.review_on = Some(day.trim().to_owned());

    let (posted, checked) = tokio::sync::oneshot::channel::<()>();
    let payment = async {
        let mut context = world.context();
        let mut posted = Some(posted);
        context
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                world
                    .wallets
                    .post(tx, &intent("first"), posting.clone(), &paid, &[])
                    .await?;
                if let Some(posted) = posted.take() {
                    posted.send(()).unwrap();
                }
                // The block waits for the payment that has checked the wallet.
                while world.db.ask(waiting).trim() == "0" {
                    tokio::task::yield_now().await;
                }
                Ok::<_, Fault>(())
            })
            .await
    };
    let block = async {
        checked.await.unwrap();
        world.run(async |w, tx| w.restrict(tx, &new).await).await
    };
    let (paid_first, blocked) = tokio::join!(payment, block);
    paid_first.unwrap();
    blocked.unwrap();
    assert!(restricted(&world.pay("second", place, bank, 10, &[]).await));
    assert_eq!(world.available(wallet).await, 90);
}

// Verifies: WAL-030, WAL-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_that_meets_a_block_still_open_waits_and_is_refused() {
    let world = World::new().await;
    let (wallet, bank) = funded(&world, 1, 100).await;
    let place = Place::Wallet(wallet);
    let waiting = "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock'";
    let day = world.db.ask("SELECT current_date + 1");
    let mut new = restriction(wallet, 1, WalletRestrictionSource::Staff);
    new.review_on = Some(day.trim().to_owned());

    let (held, locked) = tokio::sync::oneshot::channel::<()>();
    let block = async {
        let mut context = world.context();
        let mut held = Some(held);
        context
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                world.wallets.restrict(tx, &new).await?;
                if let Some(held) = held.take() {
                    held.send(()).unwrap();
                }
                // The payment waits for the block and then sees it.
                while world.db.ask(waiting).trim() == "0" {
                    tokio::task::yield_now().await;
                }
                Ok::<_, Fault>(())
            })
            .await
    };
    let payment = async {
        locked.await.unwrap();
        world.pay("late", place, bank, 10, &[]).await
    };
    let (blocked, paid) = tokio::join!(block, payment);
    blocked.unwrap();
    assert!(restricted(&paid), "{paid:?}");
    assert_eq!(world.available(wallet).await, 100);
}

// Verifies: WAL-032, WAL-034, WAL-035.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_source_lifts_and_a_person_s_block_needs_two() {
    let world = World::new().await;
    let (wallet, bank) = funded(&world, 1, 100).await;
    let place = Place::Wallet(wallet);
    let mut told = restriction(wallet, 1, WalletRestrictionSource::Risk);
    told.reason_class = crate::world::code("fraud");
    assert!(restrict(&world, told).await.is_err());
    restrict(
        &world,
        restriction(wallet, 1, WalletRestrictionSource::Order),
    )
    .await
    .unwrap();
    restrict(
        &world,
        restriction(wallet, 2, WalletRestrictionSource::Staff),
    )
    .await
    .unwrap();
    let person = StaffId::new(&*world.clock, &*world.random);
    let two = |first, second| {
        Some(TwoStaff {
            first,
            second,
            change: StaffChangeId::new(&*world.clock, &*world.random),
        })
    };
    let other = two(person, StaffId::new(&*world.clock, &*world.random));
    let lift = async |id: UuidText, source, two: Option<TwoStaff>| {
        world
            .run(async |w, tx| w.lift(tx, &id, source, "stf_one", two).await)
            .await
    };
    for (source, signatures) in [
        (WalletRestrictionSource::Staff, other),
        (WalletRestrictionSource::Order, None),
        (WalletRestrictionSource::Order, two(person, person)),
    ] {
        assert!(matches!(
            lift(key(1), source, signatures).await,
            Err(Fault::Refused(WalletError::RestrictionOfOtherSource))
        ));
    }
    lift(key(1), WalletRestrictionSource::Order, other)
        .await
        .unwrap();
    // The other block stays.
    assert!(restricted(&world.pay("a", place, bank, 10, &[]).await));
    lift(key(2), WalletRestrictionSource::Staff, other)
        .await
        .unwrap();
    world.pay("b", place, bank, 10, &[]).await.unwrap();
}
