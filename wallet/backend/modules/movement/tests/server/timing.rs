// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::sync::atomic::Ordering;

use movement::MovementState;

use crate::cancel::cancel;
use crate::world::{World, key};

// Verifies: MOV-018 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_submission_answers_with_the_present_state() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    world.outside.screen.store(3, Ordering::SeqCst);
    let slow = world.submit(&alice, &quote, key(1), true).await.unwrap();
    assert_eq!(slow.state, MovementState::Received);
    world.outside.screen.store(0, Ordering::SeqCst);
    let engine = &world.engine;
    let resumed = engine.resume(&mut world.context(), i64::MAX, 10).await;
    resumed.unwrap();
    assert_eq!(world.state_of(&slow), "completed");
    let again = world.submit(&alice, &quote, key(1), true).await.unwrap();
    assert_eq!(again.movement_id, slow.movement_id);
    assert_eq!(world.available(bob.wallet).await, 1_000);
}

// Verifies: MOV-006 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_quote_names_the_day_or_is_refused() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let day = async |answer: u8| {
        world.outside.calendar.store(answer, Ordering::SeqCst);
        let to = world.payee(&alice);
        let quoted = world.quote_out(&alice, to, 1_000).await;
        quoted.map(|quote| quote.executes_on.map(|date| date.to_string()))
    };
    assert_eq!(day(0).await.unwrap(), None);
    assert_eq!(day(1).await.unwrap(), Some("2026-03-11".to_owned()));
    assert!(day(2).await.is_err());
    assert!(day(3).await.is_err());
    // The network of the way that is open, not that of the cheaper one that is shut.
    let asked = world.outside.asked_network.lock().unwrap().clone();
    assert_eq!(asked, format!("net-of-{}", crate::sea::BANK));
}

// Verifies: MOV-093 (I).
#[tokio::test(flavor = "multi_thread")]
async fn every_event_names_its_movement() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    world.pay(&alice, bob.wallet, 1_000).await;
    world.send_out(&alice, 1_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let waits = world.send_out(&alice, 1_000).await;
    cancel(&world, &alice, &waits).await.unwrap();
    world.outside.screen.store(1, Ordering::SeqCst);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let refused = world.submit(&alice, &quote, key(2), true).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    let lacking = "SELECT count(*) FROM movement.kit_outbox WHERE NOT (data::jsonb ?& \
         array['movementId', 'quoteId', 'movementType', 'state', 'channel'])";
    assert_eq!(world.db.ask(lacking).trim(), "0");
    let kinds = "SELECT count(DISTINCT kind) FROM movement.kit_outbox";
    assert!(world.db.ask(kinds).trim().parse::<u32>().unwrap() >= 4);
}
