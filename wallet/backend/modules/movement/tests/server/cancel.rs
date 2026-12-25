// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.Cancel`, and what a movement that ends gives back.

use std::sync::atomic::Ordering;

use movement::{CancelRequest, Class, Fault, Movement, MovementError, MovementState, op};

use crate::sea::{Say, uuid};
use crate::world::{Person, World, key};

pub(crate) async fn cancel(world: &World, who: &Person, of: &Movement) -> Result<Movement, Fault> {
    let admitted = world
        .admitted::<op::Cancel>(who, None, key(world.next()))
        .unwrap();
    let request = CancelRequest {
        movement_id: of.movement_id,
        reason_code: None,
        stop_id: None,
    };
    let answer = world
        .engine
        .cancel(&mut world.context(), &admitted, request)
        .await;
    answer.map(|answer| answer.movement)
}

fn late(answer: &Result<Movement, Fault>) -> bool {
    let refused = MovementError::NotCancellable {
        recall_offered: false,
    };
    matches!(answer, Err(Fault::Refused(error)) if *error == refused)
}

fn reservation(world: &World, of: &Movement) -> String {
    let id = uuid(of.movement_id);
    let asked = format!("SELECT state FROM pricing.reservations WHERE movement_id = '{id}'");
    world.db.ask(&asked).trim().to_owned()
}

fn counted(world: &World) -> (i64, i64) {
    (
        world.number("SELECT coalesce(sum(used), 0) FROM pricing.counters"),
        world.number("SELECT coalesce(sum(reserved), 0) FROM pricing.counters"),
    )
}

/// A transfer that is authorised and waits because the guard gives no permit.
async fn waiting(world: &World, who: &Person, units: i64) -> Movement {
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let movement = world.send_out(who, units).await;
    world.outside.sea.shut.store(false, Ordering::SeqCst);
    assert_eq!(movement.state, MovementState::Authorised);
    movement
}

// Verifies: MOV-040, MOV-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_transfer_that_waits_is_cancelled_once_and_gives_everything_back() {
    let world = World::new().await;
    let (alice, eve) = (world.person(100_000).await, world.person(100_000).await);
    let movement = waiting(&world, &alice, 10_000).await;
    assert_eq!(reservation(&world, &movement), "reserved");
    assert_eq!(counted(&world).0, 0);
    assert!(counted(&world).1 > 0);
    let stranger = cancel(&world, &eve, &movement).await;
    assert!(matches!(stranger, Err(Fault::General(_))), "{stranger:?}");
    assert_eq!(world.state_of(&movement), "authorised");
    let done = cancel(&world, &alice, &movement).await.unwrap();
    assert_eq!(done.state, MovementState::Cancelled);
    let again = cancel(&world, &alice, &movement).await.unwrap();
    assert_eq!(again.state, MovementState::Cancelled);
    assert_eq!(world.available(alice.wallet).await, 100_000);
    assert_eq!(reservation(&world, &movement), "released");
    assert_eq!(counted(&world), (0, 0));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert!(world.outside.sea.sent.lock().unwrap().is_empty());
    let id = uuid(movement.movement_id);
    let events = format!(
        "SELECT count(*) FROM movement.kit_outbox WHERE subject::text = '{}'",
        movement.movement_id
    );
    assert_eq!(world.number(&events), 1, "{id}");
}

// Verifies: MOV-040. Nothing is left to cancel once it was sent or has ended.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_sent_or_has_ended_is_not_cancelled() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let sent = world.send_out(&alice, 1_000).await;
    assert!(late(&cancel(&world, &alice, &sent).await));
    let paid = world.pay(&alice, bob.wallet, 1_000).await;
    assert!(late(&cancel(&world, &alice, &paid).await));
    assert_eq!(world.state_of(&paid), "completed");
    assert_eq!(world.state_of(&sent), "pending");
    assert_eq!(reservation(&world, &sent), "reserved");
}

// Verifies: MOV-022. A failed transfer counts no more, an unknown one still does.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_transfer_gives_its_counters_back_and_an_unknown_one_keeps_them() {
    let mut world = World::new().await;
    world.ruled(15_000);
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Refused));
    let failed = world.send_out(&alice, 10_000).await;
    assert_eq!(failed.state, MovementState::Failed);
    assert_eq!(reservation(&world, &failed), "released");
    assert_eq!(counted(&world), (0, 0));
    let unknown = world.send_out(&alice, 10_000).await;
    assert_eq!(unknown.state, MovementState::Pending);
    assert_eq!(reservation(&world, &unknown), "reserved");
    let to = world.payee(&alice);
    assert!(world.quote_out(&alice, to, 10_000).await.is_err());
    sea.ask_says.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&unknown), "completed");
    assert_eq!(reservation(&world, &unknown), "confirmed");
    assert_eq!(counted(&world).1, 0);
}

// Verifies: MOV-041. Example: MOV-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_cancel_and_send_at_the_same_moment_exactly_one_wins() {
    let world = World::new().await;
    let alice = world.person(10_000_000).await;
    let sea = &world.outside.sea;
    let (mut cancelled, mut left) = (0, 0);
    for run in 0..120_u64 {
        sea.send_says
            .lock()
            .unwrap()
            .push_back(Say::Is(Class::Done));
        let movement = waiting(&world, &alice, 100).await;
        let mut context = world.context();
        let job = world.engine.resume(&mut context, i64::MAX / 2, 50);
        // The cancellation starts a little earlier or later than the job.
        let stop = async {
            tokio::time::sleep(std::time::Duration::from_micros((run % 12) * 400)).await;
            cancel(&world, &alice, &movement).await
        };
        // The first two runs fix the order, so that each side has won whatever the machine
        // does; in the others the two run together.
        let (went, stopped) = match run {
            0 => {
                let stopped = stop.await;
                (job.await, stopped)
            }
            1 => {
                let went = job.await;
                (went, stop.await)
            }
            _ => tokio::join!(job, stop),
        };
        went.unwrap();
        world.work().await;
        let asked = sea
            .sent
            .lock()
            .unwrap()
            .iter()
            .filter(|sent| sent.0 == movement.movement_id)
            .count();
        let state = world.state_of(&movement);
        if asked == 0 {
            cancelled += 1;
            assert_eq!(stopped.unwrap().state, MovementState::Cancelled);
            assert_eq!(state, "cancelled");
            assert_eq!(reservation(&world, &movement), "released");
        } else {
            left += 1;
            assert!(late(&stopped), "{stopped:?}");
            assert_eq!((asked, state.as_str()), (1, "completed"));
            assert_eq!(reservation(&world, &movement), "confirmed");
        }
        sea.send_says.lock().unwrap().clear();
    }
    assert!(cancelled > 0 && left > 0, "{cancelled} {left}");
    assert_eq!(counted(&world).1, 0);
    let held = "SELECT count(*) FROM ledger.hold WHERE state = 'active'";
    assert_eq!(world.number(held), 0);
}

// Verifies: MOV-022, MOV-040, MOV-029. The database holds this for the role of the module too.
#[tokio::test(flavor = "multi_thread")]
async fn no_role_frees_money_or_counters_of_a_movement_that_is_open() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 10_000).await;
    let waits = waiting(&world, &alice, 1_000).await;
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |role: &str, change: &str| {
        let role = format!("SET ROLE {role}");
        let written = world
            .db
            .psql("engine", &["BEGIN", cause, &role, change, "COMMIT"]);
        let refused = written.unwrap_err();
        assert!(
            refused.contains("do not agree") || refused.contains("no such change"),
            "{change}: {refused}"
        );
    };
    for of in [&sent, &waits] {
        let id = uuid(of.movement_id);
        let asked = format!("SELECT hold_id FROM movement.movement WHERE id = '{id}'");
        let hold = format!("'{}'::uuid", world.db.ask(&asked).trim());
        for state in ["released", "confirmed"] {
            by_hand(
                "pricing_write",
                &format!(
                    "UPDATE pricing.reservations SET state = '{state}' WHERE movement_id = '{id}'"
                ),
            );
        }
        by_hand(
            "ledger_write",
            &format!("SELECT ledger.release_hold({hold}, NULL, NULL, 'by-hand-{id}')"),
        );
    }
    let id = uuid(sent.movement_id);
    by_hand(
        "movement_write",
        &format!("SELECT movement.step('{id}', 'pending', 'cancelled', NULL, 1)"),
    );
    // A movement that ends must give its counters back in the same transaction.
    let id = uuid(waits.movement_id);
    by_hand(
        "movement_write",
        &format!("SELECT movement.step('{id}', 'authorised', 'cancelled', NULL, 1)"),
    );
    assert_eq!(world.state_of(&waits), "authorised");
    assert_eq!(reservation(&world, &waits), "reserved");
}

// Verifies: MOV-012, MOV-040, MOV-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_that_stops_at_any_step_is_done_by_its_repeat_or_not_begun() {
    let world = World::new().await;
    let alice = world.person(10_000_000).await;
    let mut done = 0;
    for nth in 1..=12 {
        let movement = waiting(&world, &alice, 1_000).await;
        world.engine.stop_at(nth);
        let first = cancel(&world, &alice, &movement).await;
        world.engine.stop_at(0);
        if first.is_ok() {
            done += 1;
        }
        let again = cancel(&world, &alice, &movement).await.unwrap();
        assert_eq!(again.state, MovementState::Cancelled, "{nth}");
        assert_eq!(reservation(&world, &movement), "released", "{nth}");
    }
    // The later numbers are past the last step of the call.
    assert!(done > 0 && done < 12, "{done}");
    assert_eq!(counted(&world), (0, 0));
    let held = "SELECT count(*) FROM ledger.hold WHERE state = 'active'";
    assert_eq!(world.number(held), 0);
    assert_eq!(world.available(alice.wallet).await, 10_000_000);
}
