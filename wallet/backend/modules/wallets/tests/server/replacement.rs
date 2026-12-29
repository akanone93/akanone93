// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Replacement of a currency: nothing is carried twice, left open or made from nothing.

use kit_ids::{PartyId, WalletId};
use kit_money::Currency;
use wallets::{CarryOver, Fault, Replacement, Rounding};

use crate::estates::funded;
use crate::world::{World, money};

fn terms(rate: &'static str) -> Replacement<'static> {
    Replacement {
        from: money(0).currency(),
        to: Currency::parse("NGN").unwrap(),
        rate,
        rounding: Rounding::HalfUp,
        day: "2026-01-01",
    }
}

async fn carry(world: &World, wallet: WalletId) -> Result<CarryOver, Fault> {
    let movement = world.movement();
    let from = money(0).currency();
    world
        .run(async |w, tx| w.carry_over(tx, wallet, from, movement).await)
        .await
}

fn new_units(done: &CarryOver) -> i64 {
    match done {
        CarryOver::Done { new, .. } => new.minor_units(),
        other => panic!("{other:?}"),
    }
}

// Verifies: WAL-091.
// Example: WAL-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn each_wallet_is_carried_once_and_the_sums_differ_only_by_the_rounding() {
    let world = World::new().await;
    let mut wallets: Vec<(PartyId, WalletId)> = Vec::new();
    for (nth, units) in [(1, 149_900), (2, 150_000), (3, 250_100), (4, 0)] {
        wallets.push(funded(&world, nth, units).await);
    }
    let fix = async |rate| {
        let terms = terms(rate);
        world
            .run(async |w, tx| w.fix_replacement(tx, &terms).await)
            .await
    };
    fix("0.001").await.unwrap();
    fix("0.001").await.unwrap();
    assert!(fix("0.002").await.is_err());

    // A stop after the first wallet: the rest is carried later, the first not again.
    let first = carry(&world, wallets[0].1).await.unwrap();
    assert_eq!(new_units(&first), 150);
    assert_eq!(carry(&world, wallets[0].1).await.unwrap(), first);
    let from = money(0).currency();
    let left = world
        .run(async |w, tx| w.to_carry(tx, from, None, 10).await)
        .await
        .unwrap();
    assert_eq!(left.len(), 3);
    let mut got = Vec::new();
    for (_, wallet) in &wallets[1..] {
        let (one, two) = tokio::join!(carry(&world, *wallet), carry(&world, *wallet));
        let done = one.or(two).unwrap();
        assert_eq!(carry(&world, *wallet).await.unwrap(), done);
        got.push(new_units(&done));
    }
    assert_eq!(got, [150, 250, 0]);
    let proof = world
        .run(async |w, tx| w.replacement_proof(tx, from).await)
        .await
        .unwrap();
    assert_eq!(
        (
            proof.carried,
            proof.old_total,
            proof.new_total,
            proof.remaining
        ),
        (4, 550_000, 550, 0)
    );
    assert_eq!(proof.rounded, 0);
    let booked = world
        .db
        .ask("SELECT count(*) FROM ledger.journal WHERE kind = 'currency_replacement'");
    assert_eq!(booked.trim(), "3");
    // Nothing is opened in the old currency any more.
    let late = world.open(&world.main(9, world.party())).await;
    assert!(late.is_err(), "{late:?}");
}

// Verifies: WAL-091.
#[tokio::test(flavor = "multi_thread")]
async fn a_bound_wallet_stays_and_the_role_cannot_write_a_replacement() {
    let world = World::new().await;
    let (_, wallet) = funded(&world, 1, 100).await;
    assert_eq!(carry(&world, wallet).await.unwrap(), CarryOver::Nothing);
    let block = wallets::Restriction {
        id: crate::world::key(90),
        wallet_id: wallet,
        source: wallets::WalletRestrictionSource::Guardian,
        side: wallets::WalletRestrictionSide::Outgoing,
        amount: None,
        reason_code: crate::world::code("asked"),
        reason_class: crate::world::code("asked"),
        order_ref: None,
        ends_at: None,
        review_on: None,
        set_by: "wallets".to_owned(),
    };
    world
        .run(async |w, tx| w.restrict(tx, &block).await)
        .await
        .unwrap();
    let fixed = terms("0.001");
    world
        .run(async |w, tx| w.fix_replacement(tx, &fixed).await)
        .await
        .unwrap();
    assert_eq!(carry(&world, wallet).await.unwrap(), CarryOver::Held);
    assert_eq!(world.available(wallet).await, 100);
    for statement in [
        "UPDATE wallet.replacement SET numerator = 2",
        "INSERT INTO wallet.conversion VALUES (gen_random_uuid(), gen_random_uuid(), 'ETB', \
         0, 0, NULL, gen_random_uuid())",
    ] {
        let refused = world.as_module(statement);
        assert!(refused.is_err(), "{statement}");
    }
    let halves = world.db.ask(
        "SELECT wallet.converted(5, 1, 2, 'half_up'), wallet.converted(5, 1, 2, 'half_even'), \
         wallet.converted(5, 1, 2, 'down'), wallet.converted(5, 1, 2, 'up')",
    );
    assert_eq!(halves.trim(), "3|2|2|3");
}

// Verifies: WAL-092.
#[tokio::test(flavor = "multi_thread")]
async fn during_the_period_amounts_stand_in_both_and_only_one_is_in_force() {
    let world = World::new().await;
    let fixed = terms("0.001");
    world
        .run(async |w, tx| w.fix_replacement(tx, &fixed).await)
        .await
        .unwrap();
    let from = money(0).currency();
    let day = |text| kit_ids::BusinessDate::parse(text).unwrap();
    let period = |starts, ends| (day(starts), day(ends));
    let fix = async |(starts, ends)| {
        world
            .run(async |w, tx| w.fix_both_period(tx, from, starts, ends).await)
            .await
    };
    let days = period("2000-01-01", "2999-12-31");
    fix(days).await.unwrap();
    fix(days).await.unwrap();
    assert!(fix(period("2000-01-01", "2001-01-01")).await.is_err());
    let show = async |amount, on| {
        world
            .run(async |w, tx| w.in_both(tx, amount, day(on)).await)
            .await
            .unwrap()
    };
    let before = show(money(1_500), "2000-01-02").await;
    assert_eq!(before.in_force, money(1_500));
    assert_eq!(before.other.map(kit_money::Money::minor_units), Some(2));
    let after = show(money(1_500), "2999-12-31").await;
    assert_eq!(after.in_force.minor_units(), 2);
    assert_eq!(after.other, Some(money(1_500)));
    let back = show(after.in_force, "2999-12-31").await;
    assert_eq!(back.other.map(kit_money::Money::minor_units), Some(2_000));
    let outside = show(money(1_500), "1999-12-31").await;
    assert_eq!((outside.in_force, outside.other), (money(1_500), None));
}
