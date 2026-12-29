// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money received whose program ended before the booking: the job books it once, without
//! another report of the network (MOV-031, MOV-061).

use std::sync::atomic::Ordering;

use movement::{Engine, Fault};

use crate::receiving::{Door, report, setting, statement};
use crate::world::World;

const NOW: i64 = i64::MAX / 2;

/// A report whose program ends between the decision and the booking.
async fn stopped(world: &World, engine: &Engine, said: &str) {
    engine.stop_at(1);
    let ended = report(world, engine, said).await;
    engine.stop_at(0);
    assert!(matches!(ended, Err(Fault::Stopped)), "{ended:?}");
}

fn states(world: &World) -> String {
    let asked = "SELECT string_agg(state, ',' ORDER BY amount) FROM movement.movement";
    world.db.ask(asked).trim().to_owned()
}

/// What stands on the account of money that nobody can use.
fn aside(world: &World) -> i64 {
    world.number(
        "SELECT coalesce(sum(CASE WHEN l.side = 'credit' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger.line AS l JOIN ledger.account AS a ON a.id = l.account_id \
         WHERE a.code = '2900'",
    )
}

fn close(door: &Door, number: &str) {
    door.numbers.lock().unwrap().get_mut(number).unwrap().closed = true;
}

// Verifies: MOV-061, MOV-030 (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_job_credits_what_was_decided_and_not_booked() {
    let (world, alice, engine, door, number) = setting().await;
    let said = statement("s1", "instant_in", 500, &number);
    stopped(&world, &engine, &said).await;
    assert_eq!(states(&world), "checking");
    assert_eq!(world.available(alice.wallet).await, 1_000);
    // Not before its own request had time to finish it.
    engine.resume(&mut world.context(), 0, 10).await.unwrap();
    assert_eq!(states(&world), "checking");
    for _ in 0..2 {
        engine.resume(&mut world.context(), NOW, 10).await.unwrap();
        assert_eq!(states(&world), "completed");
        assert_eq!(world.available(alice.wallet).await, 1_500);
    }
    // The network reports it once more after all.
    let again = report(&world, &engine, &said).await.unwrap().standing;
    assert_eq!(again.state, movement::MovementState::Completed);
    assert_eq!(world.available(alice.wallet).await, 1_500);
    assert_eq!(world.count("movement.kit_outbox"), "1");
    assert_eq!(
        world.count("pricing.reservations WHERE state = 'confirmed'"),
        "1"
    );
    assert!(door.cases.lock().unwrap().is_empty());
}

// Verifies: MOV-061 (F, S).
#[tokio::test(flavor = "multi_thread")]
async fn the_job_asks_again_what_may_have_changed_since() {
    let (world, alice, engine, door, number) = setting().await;
    for (nth, units) in [("c1", 500), ("c2", 501), ("c3", 502)] {
        let said = statement(nth, "instant_in", units, &number);
        stopped(&world, &engine, &said).await;
    }
    // The program that carries on may have no way to take money in: nothing is touched.
    let without = world.engine.resume(&mut world.context(), NOW, 10).await;
    without.unwrap();
    assert_eq!(states(&world), "checking,checking,checking");
    close(&door, &number);
    engine.resume(&mut world.context(), NOW, 1).await.unwrap();
    assert_eq!(states(&world), "held,held,held");
    assert_eq!(world.available(alice.wallet).await, 1_000);
    assert_eq!(aside(&world), 1_503);
    assert_eq!(*door.cases.lock().unwrap(), ["closed"; 3]);
    // What was reserved of the limits of the receiver is free again.
    assert_eq!(
        world.count("pricing.reservations WHERE state = 'reserved'"),
        "0"
    );
}

// Verifies: MOV-061 (S). A number that has gone to another wallet gets nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_number_that_changed_hands_is_not_credited_by_the_job() {
    let (world, alice, engine, door, number) = setting().await;
    let bob = world.person(0).await;
    let said = statement("n1", "instant_in", 500, &number);
    stopped(&world, &engine, &said).await;
    let to_bob = movement::Named {
        wallet: bob.wallet,
        closed: false,
    };
    door.numbers.lock().unwrap().insert(number, to_bob);
    engine.resume(&mut world.context(), NOW, 10).await.unwrap();
    assert_eq!(states(&world), "held");
    assert_eq!(world.available(alice.wallet).await, 1_000);
    assert_eq!(world.available(bob.wallet).await, 0);
    assert_eq!(aside(&world), 500);
}

// Verifies: MOV-030, MOV-061 (C). Reports and jobs side by side, which see the wallet open and
// closed by turns: the booking always is the one that was decided last.
#[tokio::test(flavor = "multi_thread")]
async fn reports_and_jobs_side_by_side_book_what_is_decided_and_only_once() {
    let (world, alice, engine, door, number) = setting().await;
    door.wavers.store(1, Ordering::SeqCst);
    let rounds = 24_i64;
    for nth in 0..rounds {
        let said = statement(&format!("w{nth}"), "instant_in", 100 + nth, &number);
        let (mut one, mut two) = (world.context(), world.context());
        // Any of them may lose; whoever comes later carries on.
        let _ = tokio::join!(
            report(&world, &engine, &said),
            report(&world, &engine, &said),
            engine.resume(&mut one, NOW, 10),
            engine.resume(&mut two, NOW, 10),
        );
    }
    door.wavers.store(0, Ordering::SeqCst);
    engine.resume(&mut world.context(), NOW, 10).await.unwrap();
    let sum = |state: &str| {
        world.number(&format!(
            "SELECT coalesce(sum(amount), 0) FROM movement.movement WHERE state = '{state}'"
        ))
    };
    let (credited, held) = (sum("completed"), sum("held"));
    assert_eq!(
        credited + held,
        (0..rounds).map(|nth| 100 + nth).sum::<i64>()
    );
    assert!(credited > 0 && held > 0, "{credited} {held}");
    assert_eq!(world.available(alice.wallet).await, 1_000 + credited);
    assert_eq!(aside(&world), held);
    assert_eq!(
        world.count(
            "ledger.journal AS j WHERE movement_id IN \
        (SELECT id FROM movement.movement)"
        ),
        rounds.to_string()
    );
    assert_eq!(
        world.count("pricing.reservations WHERE state = 'reserved'"),
        "0"
    );
}
