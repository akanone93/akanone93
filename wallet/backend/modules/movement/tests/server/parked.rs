// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks that were parked until the types were built: the same reference, return, refund and
//! reversal at the same moment, amounts and currencies that are none, and a stop at each step.

use std::sync::Arc;

use kit_db::{DbError, Tx, Work};
use movement::{
    Arrival, ArrivalCase, Arrivals, Fault, MovementError, MovementState, Named, Stated,
};

use crate::receiving::{Door, report, report_from, returned, sent_out, setting, statement};
use crate::reversal::reverse;
use crate::sea::BANK;
use crate::shops::Bench;
use crate::world::World;

const NOW: i64 = i64::MAX / 2;

/// What must hold after every attack, whichever way the money went.
pub(crate) fn settled(world: &World) {
    for check in [
        "SELECT coalesce(sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END), 0) \
         FROM ledger.line",
        "SELECT count(*) FROM ledger.hold WHERE amount <> captured + released",
        "SELECT count(*) FROM pricing.reservations WHERE state = 'reserved'",
        // Money moved once for every movement that ended well and for no other. The reversal of
        // the whole stands in the ledger under its original, that of a part under itself.
        "SELECT count(*) FROM movement.movement AS m \
         LEFT JOIN movement.reversal AS own ON own.movement_id = m.id WHERE m.state <> 'held' \
         AND (SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id = m.id) <> \
         (CASE WHEN m.state = 'completed' AND own.part IS DISTINCT FROM false THEN 1 ELSE 0 END) \
         + (SELECT count(*) FROM movement.reversal AS r WHERE r.original_id = m.id AND NOT r.part)",
        // Every booking was asked of the provider under the number of its movement.
        "SELECT count(*) FROM movement.movement AS m WHERE m.state = 'completed' \
         AND m.movement_type <> 'reversal' AND m.id NOT IN (SELECT movement_id FROM movement.sent) AND NOT EXISTS \
         (SELECT FROM wallet.kit_requests AS r WHERE r.key = m.id AND r.principal = 'movement')",
    ] {
        assert_eq!(world.db.ask(check).trim(), "0", "{check}");
    }
}

// Verifies: MOV-030, MOV-031 (C).
#[tokio::test(flavor = "multi_thread")]
async fn one_reference_told_at_once_with_other_facts_is_credited_once() {
    let (world, alice, engine, _, number) = setting().await;
    for round in 0..4 {
        let before = world.available(alice.wallet).await;
        let reference = format!("r{round}");
        let said = statement(&reference, "instant_in", 500, &number);
        let other = statement(&reference, "instant_in", 900, &number);
        let told = tokio::join!(
            report(&world, &engine, &said),
            report(&world, &engine, &other),
            report(&world, &engine, &said),
            report(&world, &engine, &other),
            report(&world, &engine, &said),
        );
        engine.resume(&mut world.context(), NOW, 10).await.unwrap();
        let got = world.available(alice.wallet).await - before;
        assert!([500, 900].contains(&got), "{got}: {told:?}");
        let first = if got == 500 { &said } else { &other };
        let last = if got == 500 { &other } else { &said };
        let stands = report(&world, &engine, first).await.unwrap().standing;
        assert_eq!(stands.state, MovementState::Completed);
        assert!(report(&world, &engine, last).await.is_err());
        assert_eq!(world.available(alice.wallet).await - before, got);
        settled(&world);
    }
    assert_eq!(world.count("movement.incoming"), "4");
}

// Verifies: MOV-012, MOV-031, MOV-061 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_report_survives_a_stop_at_every_step() {
    let (world, alice, engine, _, number) = setting().await;
    let mut steps = 0;
    for nth in 1.. {
        let before = world.available(alice.wallet).await;
        let said = statement(&format!("s{nth}"), "instant_in", 500, &number);
        engine.stop_at(nth);
        let first = report(&world, &engine, &said).await;
        engine.stop_at(0);
        // The program starts again and stops in the job as well.
        engine.stop_at(1);
        let _ = engine.resume(&mut world.context(), NOW, 10).await;
        engine.stop_at(0);
        engine.resume(&mut world.context(), NOW, 10).await.unwrap();
        let told = report(&world, &engine, &said).await.unwrap().standing;
        assert_eq!(told.state, MovementState::Completed, "step {nth}");
        assert_eq!(world.available(alice.wallet).await, before + 500);
        settled(&world);
        if first.is_ok() {
            break;
        }
        steps = nth;
    }
    assert!(steps >= 1, "{steps}");
}

/// A door whose statements name a currency that the wallet does not have.
pub(crate) struct Foreign(pub(crate) Arc<Door>);

impl Arrivals for Foreign {
    fn read(&self, connector: &str, statement: &str) -> Option<Arrival> {
        let mut arrival = self.0.read(connector, statement)?;
        let currency = kit_money::Currency::parse("XAF").ok()?;
        arrival.amount = kit_money::Money::new(currency, arrival.amount.minor_units());
        Some(arrival)
    }

    fn stated(&self, statement: &str) -> Option<Stated> {
        self.0.stated(statement)
    }

    fn named<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        number: &'t str,
    ) -> Work<'t, Option<Named>, DbError> {
        self.0.named(tx, number)
    }

    fn open_case<'t>(&'t self, tx: &'t mut Tx<'_>, case: ArrivalCase) -> Work<'t, (), DbError> {
        self.0.open_case(tx, case)
    }
}

// Verifies: MOV-030, MOV-034 (S).
#[tokio::test(flavor = "multi_thread")]
async fn amounts_that_are_none_and_another_currency_credit_nobody() {
    let (world, alice, engine, door, number) = setting().await;
    // Digits only: the sign of a number below zero is no letter of a statement.
    for (nth, units) in [0, i64::MAX, i64::MAX - 1].into_iter().enumerate() {
        let said = statement(&format!("a{nth}"), "instant_in", units, &number);
        let told = report(&world, &engine, &said).await;
        let credited = told.is_ok_and(|done| done.standing.state == MovementState::Completed);
        assert!(!credited, "{units}");
    }
    let abroad = world
        .engine
        .clone()
        .with_arrivals(Arc::new(Foreign(door.clone())));
    let said = statement("f1", "instant_in", 500, &number);
    let told = report(&world, &abroad, &said).await;
    let credited = told.is_ok_and(|done| done.standing.state == MovementState::Completed);
    assert!(!credited, "another currency");
    // What cannot be booked waits, and nobody behind it does.
    let good = statement("g1", "instant_in", 500, &number);
    engine.stop_at(1);
    let _ = report(&world, &engine, &good).await;
    engine.stop_at(0);
    let _ = engine.resume(&mut world.context(), NOW, 10).await;
    assert_eq!(world.available(alice.wallet).await, 1_500);
    let done = "SELECT string_agg(currency || ' ' || amount, ', ') FROM movement.movement \
        WHERE state NOT IN ('received', 'checking')";
    assert_eq!(world.db.ask(done), "ETB 500");
    assert_eq!(
        world.count(
            "ledger.journal AS j JOIN movement.incoming AS i ON i.movement_id = j.movement_id"
        ),
        "1"
    );
}

// Verifies: MOV-045, MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn returns_at_the_same_moment_never_give_back_more_than_was_sent() {
    let (world, sender, engine, _, _, left) = Box::pin(sent_out()).await;
    let parts = ["p1", "p2", "p3", "p4"].map(|of| returned(of, 4_000, "ref1"));
    let told = tokio::join!(
        report_from(&world, &engine, BANK, &parts[0]),
        report_from(&world, &engine, BANK, &parts[1]),
        report_from(&world, &engine, BANK, &parts[2]),
        report_from(&world, &engine, BANK, &parts[3]),
        report_from(&world, &engine, BANK, &parts[0]),
    );
    engine.resume(&mut world.context(), NOW, 10).await.unwrap();
    assert_eq!(
        world.available(sender.wallet).await,
        left + 8_000,
        "{told:?}"
    );
    let mut states = Vec::new();
    for part in &parts {
        let stands = report_from(&world, &engine, BANK, part).await.unwrap();
        states.push(stands.standing.state);
    }
    let count = |of| states.iter().filter(|state| **state == of).count();
    assert_eq!(count(MovementState::Completed), 2, "{states:?}");
    assert_eq!(count(MovementState::Held), 2, "{states:?}");
    let sum = "SELECT given || '/' || got FROM movement.given_back";
    assert_eq!(world.db.ask(sum), "8000/10000");
    settled(&world);
}

// Verifies: MOV-012, MOV-045, MOV-061 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_survives_a_stop_at_every_step() {
    let (world, sender, engine, _, _, left) = Box::pin(sent_out()).await;
    let mut given = 0;
    for nth in 1..=20 {
        let said = returned(&format!("s{nth}"), 100, "ref1");
        engine.stop_at(nth);
        let first = report_from(&world, &engine, BANK, &said).await;
        engine.stop_at(0);
        engine.resume(&mut world.context(), NOW, 10).await.unwrap();
        let told = report_from(&world, &engine, BANK, &said).await.unwrap();
        assert_eq!(told.standing.state, MovementState::Completed, "step {nth}");
        given += 100;
        assert_eq!(world.available(sender.wallet).await, left + given);
        settled(&world);
        if first.is_ok() {
            break;
        }
    }
    assert!((200..2_000).contains(&given), "{given}");
}

// Verifies: MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn refunds_at_the_same_moment_never_give_back_more_than_was_paid() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let payer = world.person(100_000).await;
    let (id, shop) = bench.merchant().await;
    let paid = bench.send(&payer, Bench::payment(&payer, id, 10_000)).await;
    let paid = paid.unwrap();
    let got = paid.received.minor_units();
    world.fund(shop.wallet, 50_000).await;
    let refund = |units| bench.send(&shop, Bench::refund(&shop, paid.movement_id, units));
    let whole = refund(got);
    let done = tokio::join!(whole, refund(4_000), refund(4_000), refund(4_000));
    let done = [done.0, done.1, done.2, done.3];
    let back: i64 = [got, 4_000, 4_000, 4_000]
        .iter()
        .zip(&done)
        .filter(|(_, answer)| answer.is_ok())
        .map(|(units, _)| units)
        .sum();
    assert!(back > 0 && back <= got, "{back}: {done:?}");
    assert_eq!(world.available(shop.wallet).await, got + 50_000 - back);
    for refused in done.iter().filter_map(|answer| answer.as_ref().err()) {
        let named = matches!(
            refused,
            Fault::Refused(MovementError::RefundExceedsPayment { .. })
        );
        assert!(named, "{refused:?}");
    }
    settled(world);
}

// Verifies: MOV-012, MOV-044, MOV-061 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_and_a_refund_survive_a_stop_at_every_step() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let payer = world.person(1_000_000).await;
    let (id, shop) = bench.merchant().await;
    world.fund(shop.wallet, 50_000).await;
    let mut steps = 0;
    for nth in 1..40 {
        let (had, kept) = (
            world.available(payer.wallet).await,
            world.available(shop.wallet).await,
        );
        world.engine.stop_at(nth);
        let paid = bench
            .send(&payer, Bench::payment(&payer, id, 1_000 + i64::from(nth)))
            .await;
        world.engine.stop_at(0);
        let whole = paid.is_ok();
        world
            .engine
            .resume(&mut world.context(), NOW, 10)
            .await
            .unwrap();
        settled(world);
        // Paid or not, but never one side alone.
        let gone = had - world.available(payer.wallet).await;
        let came = world.available(shop.wallet).await - kept;
        assert!(gone == 0 && came == 0 || gone == 1_000 + i64::from(nth) && came > 0);
        let Ok(paid) = paid else {
            steps = nth;
            continue;
        };
        world.engine.stop_at(nth % 7 + 1);
        let _ = bench
            .send(&shop, Bench::refund(&shop, paid.movement_id, 100))
            .await;
        world.engine.stop_at(0);
        world
            .engine
            .resume(&mut world.context(), NOW, 10)
            .await
            .unwrap();
        settled(world);
        let given = kept + came - world.available(shop.wallet).await;
        assert!([0, 100].contains(&given), "{given}");
        if whole && nth > steps + 7 {
            break;
        }
    }
    assert!(steps >= 5, "{steps}");
}

// Verifies: MOV-042, MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn reversals_at_the_same_moment_undo_a_movement_once() {
    let world = World::new().await;
    let sender = world.person(100_000).await;
    let extra = wallets::WalletPurpose::Extra;
    let currency = crate::world::money(0).currency();
    let receiver = world.wallet_in(sender.party, extra, currency).await;
    let paid = world.pay(&sender, receiver, 5_000).await;
    let id = paid.movement_id;
    let done = tokio::join!(
        reverse(&world, id, true, 901, None),
        reverse(&world, id, true, 902, None),
        reverse(&world, id, true, 903, Some(3_000)),
        reverse(&world, id, true, 904, Some(3_000)),
    );
    let done = [done.0, done.1, done.2, done.3];
    let taken: Vec<_> = done
        .iter()
        .filter_map(|answer| answer.as_ref().ok())
        .collect();
    assert_eq!(taken.len(), 1, "{done:?}");
    let undone = world.available(sender.wallet).await - 95_000;
    assert!([5_000, 3_000].contains(&undone), "{undone}");
    assert_eq!(world.available(receiver).await, 5_000 - undone);
    // What was undone is itself never undone.
    let mirror = taken[0].movement.movement_id;
    let again = reverse(&world, mirror, true, 905, None).await;
    assert!(again.is_err(), "{again:?}");
    settled(&world);
}
