// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Outcomes that stay unknown or are contradicted: the hold, the exception and the queue.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kit_db::Work;
use kit_ids::MovementId;
use movement::{Class, Contradiction, Exceptions, Movement, MovementState, NoAnswer, Request};

use crate::sea::{BANK, Say, answer, uuid};
use crate::world::World;

#[derive(Default)]
struct Settlement {
    down: AtomicBool,
    opened: Mutex<Vec<(MovementId, bool)>>,
}

impl Exceptions for Settlement {
    fn open<'a>(&'a self, of: &'a Contradiction) -> Work<'a, (), NoAnswer> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(NoAnswer);
            }
            assert_eq!(of.amount, crate::world::money(10_000));
            assert!(of.at_ms > 0);
            self.opened
                .lock()
                .unwrap()
                .push((of.movement, of.carried_out));
            Ok(())
        })
    }
}

fn hold(world: &World, of: &Movement) -> String {
    let id = uuid(of.movement_id);
    let asked = format!(
        "SELECT h.state || ' ' || (h.expires_at > to_timestamp(d.deadline_ms / 1000))::text \
         FROM movement.movement AS m JOIN ledger.hold AS h ON h.id = m.hold_id \
         JOIN movement.deadline AS d ON d.movement_id = m.id WHERE m.id = '{id}'"
    );
    world.db.ask(&asked).trim().to_owned()
}

// Verifies: MOV-029 (F), MOV-113 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_whose_deadline_passes_unknown_is_prolonged_and_never_ends() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 1_000).await;
    let other = world.send_out(&alice, 3_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let waiting = world.send_out(&alice, 2_000).await;
    assert_eq!(hold(&world, &sent), "active false");
    world.at("2027-05-01T09:00:00.000Z");
    world.turn_day("2027-05-01").await;
    for _ in 0..2 {
        world.work().await;
        for of in [&sent, &other] {
            assert_eq!(hold(&world, of), "active true");
        }
    }
    assert_eq!(world.state_of(&sent), "pending");
    assert_eq!(world.state_of(&other), "pending");
    // What never left is not unknown: it ends, and its money is free again.
    assert_eq!(world.state_of(&waiting), "failed");
    assert!(hold(&world, &waiting).starts_with("released"));
    assert_eq!(world.count("movement.alert WHERE kind = 'deadline'"), "2");
    let prolonged = "ledger.hold_change WHERE kind = 'extended'";
    assert_eq!(world.count(prolonged), "2");
}

// Verifies: MOV-025 (I).
#[tokio::test(flavor = "multi_thread")]
async fn an_outcome_that_stays_unknown_enters_the_queue_after_its_age() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 1_000).await;
    let queue = async || {
        let mut context = world.context();
        let listed = world.engine.unknown_queue(&mut context, None, 10).await;
        let listed = listed.unwrap();
        listed.iter().map(|one| one.movement).collect::<Vec<_>>()
    };
    world.at("2026-03-10T09:14:00.000Z");
    world.work().await;
    assert_eq!(queue().await, []);
    world.at("2026-03-10T09:16:00.000Z");
    world.work().await;
    assert_eq!(queue().await, [sent.movement_id]);
    world
        .outside
        .sea
        .ask_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Done));
    world.at("2026-03-10T10:00:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&sent), "completed");
    assert_eq!(queue().await, []);
}

// Verifies: MOV-026. Example: MOV-026/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_contradiction_is_kept_and_opens_one_exception() {
    let mut world = World::new().await;
    let settlement = Arc::new(Settlement::default());
    let alice = world.person(100_000).await;
    world
        .outside
        .sea
        .send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Refused));
    let failed = world.send_out(&alice, 10_000).await;
    assert_eq!(failed.state, MovementState::Failed);
    let request_key = world.outside.sea.sent.lock().unwrap()[0].1;
    let request = Request {
        movement: failed.movement_id,
        connector: BANK,
        request_key,
    };
    let late = answer(Say::Is(Class::Done), request, 10_000).unwrap();
    let papers = &world.outside.sea.papers;
    papers.lock().unwrap().insert("bGF0ZQ==".to_owned(), late);
    for _ in 0..2 {
        let told =
            crate::sending_faults::report(&world, failed.movement_id, BANK, "bGF0ZQ==").await;
        assert_eq!(told.unwrap().state, MovementState::Failed);
    }
    assert_eq!(world.count("movement.contradiction"), "1");
    // Without the port the entry stays open.
    world.work().await;
    assert_eq!(world.count("movement.exception"), "0");
    world.engine = world.engine.clone().with_exceptions(settlement.clone());
    settlement.down.store(true, Ordering::SeqCst);
    world.work().await;
    assert_eq!(world.count("movement.exception"), "0");
    settlement.down.store(false, Ordering::SeqCst);
    world.work().await;
    world.work().await;
    let opened = settlement.opened.lock().unwrap().clone();
    assert_eq!(opened, [(failed.movement_id, true)]);
    assert_eq!(world.count("movement.exception"), "1");
    assert_eq!(world.state_of(&failed), "failed");
    assert_eq!(world.available(alice.wallet).await, 100_000);
}
