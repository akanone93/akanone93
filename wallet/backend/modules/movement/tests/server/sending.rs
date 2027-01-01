// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money sent out: the answers of the external system and what each of them may do.

use std::sync::atomic::Ordering;

use movement::{Class, MovementOutcome, MovementState};

use crate::sea::{BANK, Say, uuid};
use crate::world::World;

// Verifies: MOV-020, MOV-021, MOV-023, MOV-024, MOV-027, MOV-028. Example: MOV-024/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_transfer_is_reserved_sent_once_and_booked_once() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 10_000).await;
    assert_eq!(sent.state, MovementState::Pending);
    assert_eq!(sent.outcome, MovementOutcome::Unknown);
    assert_eq!(
        sent.route.as_ref().map(kit_contract::Code::as_str),
        Some(BANK)
    );
    let total = sent.total.unwrap().minor_units();
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
    // Before the time of the schedule nothing is asked, and nothing is sent again.
    world.work().await;
    let sea = &world.outside.sea;
    sea.ask_says.lock().unwrap().extend([
        Say::Silence,
        Say::Is(Class::Unknown),
        Say::Is(Class::Done),
    ]);
    for minute in ["2026-03-10T09:00:10.000Z", "2026-03-10T09:01:00.000Z"] {
        world.at(minute);
        world.work().await;
        assert_eq!(world.state_of(&sent), "pending");
    }
    world.at("2026-03-10T09:05:00.000Z");
    // Side by side, the same answer twice has one effect.
    sea.ask_says.lock().unwrap().push_back(Say::Is(Class::Done));
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.engine.resume(&mut one, i64::MAX / 2, 50),
        world.engine.resume(&mut two, i64::MAX / 2, 50),
    );
    first.unwrap();
    second.unwrap();
    world.work().await;
    assert_eq!(world.state_of(&sent), "completed");
    assert_eq!(sea.sent.lock().unwrap().len(), 1);
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
    let id = uuid(sent.movement_id);
    let journals = format!("SELECT count(*) FROM ledger.journal WHERE movement_id = '{id}'");
    assert_eq!(world.number(&journals), 1);
    let held = "SELECT count(*) FROM ledger.hold WHERE state = 'active'";
    assert_eq!(world.number(held), 0);
    let events = format!(
        "SELECT string_agg(kind || (data::jsonb ? 'noticeDue')::text, ' ' ORDER BY sequence) \
         FROM movement.kit_outbox WHERE subject::text = '{}'",
        sent.movement_id
    );
    // It waits, the customer is told that it waits long, and it ends.
    let told = "movement.pending.v1false movement.pending.v1true movement.completed.v1false";
    assert_eq!(world.db.ask(&events).trim(), told);
}

// Verifies: MOV-022, MOV-026. Example: MOV-026/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_frees_the_money_and_a_later_success_is_only_raised() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Refused));
    let sent = world.send_out(&alice, 10_000).await;
    assert_eq!(sent.state, MovementState::Failed);
    assert_eq!(
        sent.reason.as_ref().map(kit_contract::Code::as_str),
        Some("WLT-1112")
    );
    assert_eq!(world.available(alice.wallet).await, 100_000);
    // The network later reports success, by a genuine statement of the connector.
    let late = crate::sea::answer(
        Say::Is(Class::Done),
        movement::Request {
            movement: sent.movement_id,
            connector: BANK,
            request_key: sea.sent.lock().unwrap()[0].1,
        },
        10_000,
    )
    .unwrap();
    sea.papers
        .lock()
        .unwrap()
        .insert("bGF0ZQ==".to_owned(), late);
    let told = crate::sending_faults::report(&world, sent.movement_id, BANK, "bGF0ZQ==").await;
    assert_eq!(told.unwrap().state, MovementState::Failed);
    world.work().await;
    assert_eq!(world.state_of(&sent), "failed");
    assert_eq!(
        world.count("movement.alert WHERE kind = 'contradiction'"),
        "1"
    );
    assert_eq!(world.available(alice.wallet).await, 100_000);
}

// Verifies: MOV-022, MOV-023, MOV-024 (C).
#[tokio::test(flavor = "multi_thread")]
async fn answers_of_another_request_amount_currency_or_connector_change_nothing() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.send_says
        .lock()
        .unwrap()
        .push_back(Say::OtherAmount(Class::Done));
    let sent = world.send_out(&alice, 10_000).await;
    assert_eq!(sent.state, MovementState::Pending);
    sea.ask_says.lock().unwrap().extend([
        Say::OtherKey(Class::Done),
        Say::OtherCurrency(Class::Done),
        Say::OtherConnector(Class::Refused),
        Say::OtherKey(Class::NotKnown),
    ]);
    for minute in ["09:10", "09:20", "09:30", "09:40"] {
        world.at(&format!("2026-03-10T{minute}:00.000Z"));
        world.work().await;
        assert_eq!(world.state_of(&sent), "pending");
    }
    assert_eq!(world.count("movement.verdict"), "0");
    assert_eq!(world.count("movement.alert WHERE kind = 'mismatch'"), "1");
    assert_eq!(world.count("movement.alert WHERE kind = 'unknown'"), "1");
    // The deadline passes with the outcome unknown: the money stays reserved.
    world.at("2027-05-01T09:00:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&sent), "pending");
    assert_eq!(world.count("movement.alert WHERE kind = 'deadline'"), "1");
    let total = sent.total.unwrap().minor_units();
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
}

// Verifies: MOV-022. A "not known" proves nothing early, late or after an acceptance (C).
#[tokio::test(flavor = "multi_thread")]
async fn not_known_is_a_proof_only_in_its_time() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    let early = world.send_out(&alice, 1_000).await;
    sea.send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Accepted));
    let accepted = world.send_out(&alice, 2_000).await;
    // Too early: `not_after` is 09:01 and `not_found_after` 2 min.
    world.at("2026-03-10T09:02:59.000Z");
    sea.ask_says
        .lock()
        .unwrap()
        .extend([Say::Is(Class::NotKnown), Say::Is(Class::NotKnown)]);
    world.work().await;
    assert_eq!(world.state_of(&early), "pending");
    assert_eq!(world.state_of(&accepted), "pending");
    world.at("2026-03-10T09:10:00.000Z");
    sea.ask_says
        .lock()
        .unwrap()
        .extend([Say::Is(Class::NotKnown), Say::Is(Class::NotKnown)]);
    world.work().await;
    assert_eq!(world.state_of(&early), "failed");
    assert_eq!(world.state_of(&accepted), "pending");
    // Past `kept_for` it proves nothing again.
    world.at("2026-03-10T09:00:00.000Z");
    let late = world.send_out(&alice, 3_000).await;
    world.at("2026-05-10T09:00:00.000Z");
    world.turn_day("2026-05-10").await;
    sea.ask_says
        .lock()
        .unwrap()
        .extend([Say::Is(Class::NotKnown), Say::Is(Class::NotKnown)]);
    world.work().await;
    assert_eq!(world.state_of(&late), "pending");
    assert_eq!(world.state_of(&accepted), "pending");
    // Days later the answer comes, and the money is taken once.
    world.at("2026-05-10T10:00:00.000Z");
    sea.ask_says
        .lock()
        .unwrap()
        .extend([Say::Is(Class::Done), Say::Is(Class::Done)]);
    world.work().await;
    assert_eq!(world.state_of(&late), "completed");
    assert_eq!(world.state_of(&accepted), "completed");
    assert_eq!(sea.sent.lock().unwrap().len(), 3);
}

// Verifies: MOV-020, MOV-029, MOV-100. Without a permission nothing leaves (F).
#[tokio::test(flavor = "multi_thread")]
async fn while_the_gate_is_shut_the_money_stays_reserved_and_nothing_leaves() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    sea.shut.store(true, Ordering::SeqCst);
    // The deadline comes while the payment may still leave. The ledger takes no hold that has
    // ended by the clock of its server, so the day lies ahead.
    world.at("2027-05-01T09:00:00.000Z");
    world.turn_day("2027-05-01").await;
    sea.rules.lock().unwrap().deadline_ms = 20 * crate::sea::MINUTE;
    let waiting = world.send_out(&alice, 10_000).await;
    assert_eq!(waiting.state, MovementState::Authorised);
    assert!(waiting.hold_id.is_some());
    let total = waiting.total.unwrap().minor_units();
    world.at("2027-05-01T09:30:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&waiting), "authorised");
    assert!(sea.sent.lock().unwrap().is_empty());
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
    assert_eq!(world.count("movement.alert WHERE kind = 'deadline'"), "1");
    // The payee has changed since the confirmation: nothing leaves.
    sea.shut.store(false, Ordering::SeqCst);
    for (_, payee) in sea.payees.lock().unwrap().values_mut() {
        "BANKXXAA 999".clone_into(&mut payee.account);
    }
    world.at("2027-05-01T09:30:30.000Z");
    world.work().await;
    assert!(sea.sent.lock().unwrap().is_empty());
    assert_eq!(world.state_of(&waiting), "authorised");
}

// Verifies: MOV-013, MOV-023. Refused before anything is reserved, and never another route (S).
#[tokio::test(flavor = "multi_thread")]
async fn what_may_not_be_sent_out_is_refused_at_the_quote() {
    let world = World::new().await;
    let (alice, eve) = (world.person(100_000).await, world.person(100_000).await);
    let to = world.payee(&alice);
    let stranger = world.quote_out(&eve, to, 1_000).await;
    assert!(stranger.is_err(), "the account of another person");
    let above = world.quote_out(&alice, to, 100_000).await;
    assert!(above.is_err(), "no room for the fee");
    world.outside.screen.store(2, Ordering::SeqCst);
    let quote = world.quote_out(&alice, to, 1_000).await.unwrap();
    let refused = world
        .submit(&alice, &quote, crate::world::key(world.next()), true)
        .await
        .unwrap();
    assert_eq!(
        refused.state,
        MovementState::Refused,
        "no screening, no payment"
    );
    assert_eq!(world.count("ledger.hold"), "0");
}

// Verifies: MOV-021, MOV-023, MOV-100. What is reserved is not there to spend, and a wallet (F).
// that is blocked meanwhile still pays what has left.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_or_emptied_wallet_still_pays_what_has_left_and_nothing_more() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_575).await, world.person(0).await);
    let sea = &world.outside.sea;
    sea.instant.store(true, Ordering::SeqCst);
    let sent = world.send_out(&alice, 10_000).await;
    assert_eq!(sent.movement_type.as_str(), "instant_out");
    assert_eq!(world.available(alice.wallet).await, 0);
    assert!(world.quote(&alice, bob.wallet, 1).await.is_err());
    crate::refusals::restrict(
        &world,
        alice.wallet,
        wallets::WalletRestrictionSide::Outgoing,
    )
    .await;
    sea.ask_says.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&sent), "completed");
    assert_eq!(
        world.number("SELECT count(*) FROM ledger.hold WHERE state = 'active'"),
        0
    );
}

// Verifies: MOV-091 (I, F).
#[tokio::test(flavor = "multi_thread")]
async fn whoever_waits_long_is_told_once_and_a_finished_payment_tells_nobody() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let (quick, slow) = (
        world.send_out(&alice, 1_000).await,
        world.send_out(&alice, 2_000).await,
    );
    let told = |of: &movement::Movement| {
        world.number(&format!(
            "SELECT count(*) FROM movement.kit_outbox WHERE subject = '{}' \
             AND kind = 'movement.pending.v1' AND (data::jsonb ->> 'noticeDue')::boolean",
            of.movement_id
        ))
    };
    // At its bound of ten seconds nobody is told yet, and the quick one ends before.
    let answers = &world.outside.sea.ask_says;
    answers.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:00:10.000Z");
    world.work().await;
    assert_eq!((told(&quick), told(&slow)), (0, 0));
    let ended = [&quick, &slow].map(|one| world.state_of(one));
    assert!(ended.contains(&"completed".to_owned()), "{ended:?}");
    // A stop at any step tells neither twice nor never.
    world.at("2026-03-10T09:00:11.000Z");
    for nth in 1..8 {
        world.engine.stop_at(nth);
        let _ = world
            .engine
            .resume(&mut world.context(), i64::MAX / 2, 50)
            .await;
    }
    world.engine.stop_at(0);
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.engine.resume(&mut one, i64::MAX / 2, 50),
        world.engine.resume(&mut two, i64::MAX / 2, 50),
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(told(&quick) + told(&slow), 1);
    world.at("2026-03-10T10:00:00.000Z");
    world.work().await;
    assert_eq!(told(&quick) + told(&slow), 1);
    // The role itself cannot tell it earlier, again, or of a finished payment.
    for of in [&quick, &slow] {
        let id = uuid(of.movement_id);
        let ask = format!("SELECT 1 / movement.tell_pending('{id}', 0, 9000000000000)::int");
        assert!(crate::reversal::by_hand(&world, true, &[&ask]).is_err());
    }
    let own =
        "INSERT INTO movement.notice (movement_id, at_ms) SELECT id, 1 FROM movement.movement";
    assert!(crate::reversal::by_hand(&world, true, &[own]).is_err());
}
