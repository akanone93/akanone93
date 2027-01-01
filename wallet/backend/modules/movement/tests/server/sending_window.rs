// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that may not leave: the guard is away, refuses, or answers too late.

use std::sync::atomic::Ordering;

use kit_contract::Code;
use movement::{Class, Movement, MovementState};

use crate::cancel::cancel;
use crate::sea::{BANK, Say, Sea, answer, uuid};
use crate::sending_faults::{report, settled};
use crate::world::{World, key};

const IN_TIME: &str = "2026-03-10T09:59:59.000Z";
const TOO_LATE: &str = "2026-03-10T10:00:00.000Z";

fn reason_of(world: &World, movement: &Movement) -> String {
    let id = uuid(movement.movement_id);
    let asked = format!("SELECT coalesce(reason, '') FROM movement.movement WHERE id = '{id}'");
    world.db.ask(&asked).trim().to_owned()
}

fn told_of_end(world: &World, movement: &Movement) -> i64 {
    world.number(&format!(
        "SELECT count(*) FROM movement.kit_outbox WHERE kind = 'movement.failed.v1' \
         AND subject::text = '{}'",
        movement.movement_id
    ))
}

// Verifies: MOV-113, MOV-114 (F).
#[tokio::test(flavor = "multi_thread")]
async fn what_could_not_leave_in_time_ends_once_and_gives_the_money_back() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.shut.store(true, Ordering::SeqCst);
    let waiting = world.send_out(&alice, 10_000).await;
    world.at(IN_TIME);
    world.work().await;
    assert_eq!(world.state_of(&waiting), "authorised");
    assert!(world.available(alice.wallet).await < 100_000);
    world.at(TOO_LATE);
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.engine.resume(&mut one, i64::MAX / 2, 50),
        world.engine.resume(&mut two, i64::MAX / 2, 50),
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(world.state_of(&waiting), "failed");
    assert_eq!(reason_of(&world, &waiting), "WLT-1113");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    // The guard is back, with a permission that would still be valid: it never leaves.
    sea.shut.store(false, Ordering::SeqCst);
    valid_until(sea, "2026-03-10T10:30:00.000Z");
    world.work().await;
    assert!(sea.sent.lock().unwrap().is_empty());
    assert_eq!(told_of_end(&world, &waiting), 1);
    assert!(cancel(&world, &alice, &waiting).await.is_err());
    assert_eq!(world.available(alice.wallet).await, 100_000);
    settled(&world);
}

/// Sets the end of every permission that the guard gives from now on.
fn valid_until(sea: &Sea, end: &'static str) {
    *sea.until.lock().unwrap() = end;
}

// Verifies: MOV-112 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn what_the_guard_refuses_ends_at_once_and_is_not_asked_about_again() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.refuses.store(true, Ordering::SeqCst);
    let refused = world.send_out(&alice, 10_000).await;
    assert_eq!(refused.state, MovementState::Failed);
    assert_eq!(refused.reason.as_ref().map(Code::as_str), Some("WLT-1120"));
    assert_eq!(world.available(alice.wallet).await, 100_000);
    sea.refuses.store(false, Ordering::SeqCst);
    world.at("2026-03-10T09:00:30.000Z");
    world.work().await;
    assert_eq!(sea.permits.load(Ordering::SeqCst), 1);
    assert!(sea.sent.lock().unwrap().is_empty());
    assert_eq!(world.state_of(&refused), "failed");
    assert_eq!(told_of_end(&world, &refused), 1);
    settled(&world);
}

// Verifies: MOV-113 (F). Example: MOV-113/a. Fault: F-53.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_guard_is_away_payments_wait_and_then_each_leaves_once() {
    let world = World::new().await;
    let alice = world.person(10_000_000).await;
    let sea = &world.outside.sea;
    sea.shut.store(true, Ordering::SeqCst);
    let mut waiting = Vec::new();
    for _ in 0..50 {
        let one = world.send_out(&alice, 1_000).await;
        assert_eq!(one.state, MovementState::Authorised);
        waiting.push(one);
    }
    let before = world.available(alice.wallet).await;
    let withdrawn = waiting.split_off(47);
    for one in &withdrawn {
        let ended = cancel(&world, &alice, one).await.unwrap();
        assert_eq!(ended.state, MovementState::Cancelled);
    }
    let back: i64 = withdrawn
        .iter()
        .map(|one| one.total.unwrap().minor_units())
        .sum();
    assert_eq!(world.available(alice.wallet).await, before + back);
    world.at("2026-03-10T09:01:30.000Z");
    valid_until(sea, "2026-03-10T09:03:00.000Z");
    sea.shut.store(false, Ordering::SeqCst);
    sea.send_says
        .lock()
        .unwrap()
        .extend([Say::Is(Class::Done); 47]);
    for _ in 0..3 {
        world.work().await;
    }
    let mut left: Vec<_> = sea.sent.lock().unwrap().iter().map(|sent| sent.0).collect();
    left.sort_unstable();
    let mut wanted: Vec<_> = waiting.iter().map(|one| one.movement_id).collect();
    wanted.sort_unstable();
    assert_eq!(left, wanted);
    for one in &waiting {
        assert_eq!(world.state_of(one), "completed");
    }
    settled(&world);
}

// Verifies: MOV-114 (P, F).
#[tokio::test(flavor = "multi_thread")]
async fn a_permission_that_outlives_the_time_for_the_sending_lets_nothing_out() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    valid_until(sea, "2026-03-10T10:00:00.001Z");
    let waiting = world.send_out(&alice, 10_000).await;
    assert_eq!(waiting.state, MovementState::Authorised);
    assert!(sea.sent.lock().unwrap().is_empty());
    assert_eq!(world.count("movement.alert WHERE kind = 'mismatch'"), "1");
    valid_until(sea, "2026-03-10T10:00:00.000Z");
    world.at(IN_TIME);
    world.work().await;
    assert_eq!(sea.sent.lock().unwrap().len(), 1);
    assert_eq!(world.state_of(&waiting), "pending");
    // What has left is not ended by the time: only the word of the external system counts.
    world.at("2026-03-10T10:20:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&waiting), "pending");
    settled(&world);
}

// Verifies: MOV-113, MOV-114 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_neither_gives_up_early_nor_sends_late() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.shut.store(true, Ordering::SeqCst);
    let waiting = world.send_out(&alice, 10_000).await;
    let id = uuid(waiting.movement_id);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let engine = |sql: &str| {
        let all = ["BEGIN", cause, "SET ROLE movement_write", sql, "COMMIT"];
        world.db.psql("engine", &all)
    };
    let asked = format!("SELECT send_until_ms FROM movement.deadline WHERE movement_id = '{id}'");
    let until = world.number(&asked);
    let early = until - 1;
    let give_up =
        format!("SELECT movement.step('{id}', 'authorised', 'failed', 'WLT-1113', {early})");
    let refused = engine(&give_up).unwrap_err();
    assert!(refused.contains("has not ended"), "{refused}");
    for (sent, not_after) in [(until, until), (early, until + 1)] {
        let send = format!(
            "SELECT movement.send(ARRAY['{id}', gen_random_uuid(), gen_random_uuid(), \
             gen_random_uuid()]::uuid[], 'bank-1', 'only_route', \
             ARRAY[{not_after}, {sent}, 1, 86400000, 1])"
        );
        let refused = engine(&send).unwrap_err();
        assert!(refused.contains("has ended"), "{refused}");
    }
    let moved = format!(
        "UPDATE movement.deadline SET send_until_ms = send_until_ms + 1 WHERE movement_id = '{id}'"
    );
    assert!(engine(&moved).unwrap_err().contains("permission denied"));
    assert_eq!(world.number(&asked), until);
    assert_eq!(world.state_of(&waiting), "authorised");
}

// Verifies: MOV-112, MOV-113, MOV-061 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_boundary_of_giving_up_leaves_the_money_whole() {
    for refuses in [false, true] {
        let world = World::new().await;
        let alice = world.person(1_000_000).await;
        let sea = &world.outside.sea;
        let mut boundaries = 0;
        for nth in 1.. {
            world.at("2026-03-10T09:00:00.000Z");
            sea.shut.store(true, Ordering::SeqCst);
            let waiting = world.send_out(&alice, 1_000).await;
            sea.refuses.store(refuses, Ordering::SeqCst);
            sea.shut.store(!refuses, Ordering::SeqCst);
            if !refuses {
                world.at(TOO_LATE);
            }
            world.engine.stop_at(nth);
            let _ = world
                .engine
                .resume(&mut world.context(), i64::MAX / 2, 50)
                .await;
            world.engine.stop_at(0);
            settled(&world);
            let stopped = world.state_of(&waiting) != "failed";
            world.work().await;
            assert_eq!(world.state_of(&waiting), "failed", "boundary {nth}");
            assert_eq!(told_of_end(&world, &waiting), 1, "boundary {nth}");
            settled(&world);
            if !stopped {
                break;
            }
            boundaries = nth;
        }
        assert!(boundaries >= 3, "{boundaries}");
        assert_eq!(world.available(alice.wallet).await, 1_000_000);
        assert!(sea.sent.lock().unwrap().is_empty());
    }
}

// Verifies: MOV-041, MOV-113 (F, P). Cancelling, giving up and sending at the same time.
#[tokio::test(flavor = "multi_thread")]
async fn of_cancelling_giving_up_and_sending_exactly_one_wins() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let sea = &world.outside.sea;
    for nth in 0..12 {
        world.at("2026-03-10T09:00:00.000Z");
        sea.shut.store(true, Ordering::SeqCst);
        let waiting = world.send_out(&alice, 1_000).await;
        let before = world.available(alice.wallet).await;
        sea.shut.store(false, Ordering::SeqCst);
        valid_until(sea, "2026-03-10T10:00:00.000Z");
        world.at(if nth % 2 == 0 { IN_TIME } else { TOO_LATE });
        sea.send_says
            .lock()
            .unwrap()
            .push_back(Say::Is(Class::Done));
        let (mut one, mut two) = (world.context(), world.context());
        let (_, _, _) = tokio::join!(
            world.engine.resume(&mut one, i64::MAX / 2, 50),
            cancel(&world, &alice, &waiting),
            world.engine.resume(&mut two, i64::MAX / 2, 50),
        );
        world.work().await;
        sea.send_says.lock().unwrap().clear();
        let left = sea
            .sent
            .lock()
            .unwrap()
            .iter()
            .any(|sent| sent.0 == waiting.movement_id);
        let state = world.state_of(&waiting);
        let total = waiting.total.unwrap().minor_units();
        let after = world.available(alice.wallet).await;
        if left {
            assert_eq!(state, "completed");
            assert_eq!(after, before);
        } else {
            assert!(state == "cancelled" || state == "failed", "{state}");
            assert_eq!(after, before + total);
        }
        settled(&world);
    }
}

// Verifies: MOV-024, MOV-025 (F, P). Fault: F-23.
#[tokio::test(flavor = "multi_thread")]
async fn a_callback_before_the_answer_counts_once() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let sea = &world.outside.sea;
    for nth in 0..8 {
        world.at("2026-03-10T09:00:00.000Z");
        // The request has left and its answer is not here yet.
        let sent = world.send_out(&alice, 1_000).await;
        assert_eq!(sent.state, MovementState::Pending);
        let request_key = sea.sent.lock().unwrap().last().unwrap().1;
        let request = movement::Request {
            movement: sent.movement_id,
            connector: BANK,
            request_key,
        };
        let told = answer(Say::Is(Class::Done), request, 1_000).unwrap();
        sea.papers.lock().unwrap().insert("Y2I=".to_owned(), told);
        // The answer is the same, or it says the opposite.
        let late = if nth % 2 == 0 {
            Class::Done
        } else {
            Class::Refused
        };
        sea.ask_says.lock().unwrap().push_back(Say::Is(late));
        world.at("2026-03-10T09:00:10.000Z");
        let mut working = world.context();
        if nth < 4 {
            report(&world, sent.movement_id, BANK, "Y2I=")
                .await
                .unwrap();
            world.work().await;
        } else {
            let (_, done) = tokio::join!(
                report(&world, sent.movement_id, BANK, "Y2I="),
                world.engine.resume(&mut working, i64::MAX / 2, 50),
            );
            done.unwrap();
        }
        world.work().await;
        sea.ask_says.lock().unwrap().clear();
        let state = world.state_of(&sent);
        if nth < 4 || late == Class::Done {
            assert_eq!(state, "completed", "{nth}");
        } else {
            assert!(state == "completed" || state == "failed", "{state}");
        }
        let id = uuid(sent.movement_id);
        let verdicts = format!("SELECT count(*) FROM movement.verdict WHERE movement_id = '{id}'");
        assert_eq!(world.number(&verdicts), 1);
        settled(&world);
    }
}

// Verifies: STL-041 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_counterparty_that_is_cut_off_gets_no_new_movement_and_finishes_what_is_under_way() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let under_way = world.send_out(&alice, 10_000).await;
    let to = world.payee(&alice);
    let quoted = world.quote_out(&alice, to, 5_000).await.unwrap();
    let held = world.available(alice.wallet).await;
    let cut = |off: bool| {
        for route in &mut world.outside.sea.rules.lock().unwrap().routes {
            route.cut_off = off;
        }
    };
    cut(true);
    let refused = world.quote_out(&alice, to, 5_000).await.unwrap_err();
    assert!(matches!(refused, movement::Fault::CutOff(_)), "{refused:?}");
    // A quote from before gives no new movement either, and nothing is reserved.
    let late = world.submit(&alice, &quoted, key(world.next()), true).await;
    let late = late.unwrap();
    let id = uuid(late.movement_id);
    let reason = format!("SELECT reason FROM movement.movement WHERE id = '{id}'");
    assert_eq!(world.db.ask(&reason).trim(), "WLT-1262");
    assert_eq!(world.state_of(&late), "refused");
    assert_eq!(world.available(alice.wallet).await, held);
    // What was authorised before leaves, once.
    world.outside.sea.shut.store(false, Ordering::SeqCst);
    world.work().await;
    assert_eq!(world.state_of(&under_way), "pending");
    assert_eq!(world.outside.sea.sent.lock().unwrap().len(), 1);
    // Below the first share it opens again.
    cut(false);
    let again = world.send_out(&alice, 5_000).await;
    assert_eq!(world.state_of(&again), "pending");
}

// Verifies: MOV-113 (F).
#[tokio::test(flavor = "multi_thread")]
async fn what_was_authorised_before_the_time_was_kept_ends_and_frees_its_money() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let waiting = world.send_out(&alice, 10_000).await;
    // As the migration finds it: a row without the new column.
    let id = uuid(waiting.movement_id);
    let found =
        format!("UPDATE movement.deadline SET send_until_ms = NULL WHERE movement_id = '{id}'");
    let off = "ALTER TABLE movement.deadline DISABLE TRIGGER ALL";
    world.db.psql("postgres", &[off, &found]).unwrap();
    world.outside.sea.shut.store(false, Ordering::SeqCst);
    world.work().await;
    assert_eq!(world.state_of(&waiting), "failed");
    assert_eq!(reason_of(&world, &waiting), "WLT-1113");
    assert!(world.outside.sea.sent.lock().unwrap().is_empty());
    assert_eq!(world.available(alice.wallet).await, 100_000);
}
