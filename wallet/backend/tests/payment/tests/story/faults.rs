// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The same payment with everything that goes wrong.

use identity::IdentityError;
use kit_contract::registry::{ModuleError, code};
use kit_errors::{Failure, GeneralError};
use movement::{Movement, MovementError, MovementQuote, MovementState};

use crate::customer::{Customer, Ready, code_of};
use crate::join::{open_joint, restrict};
use crate::load::all;
use crate::world::World;

pub(crate) const FUNDS: i64 = 100_000;
/// A daily limit that no case of its own reaches.
const DAILY: i64 = 10_000_000;

fn of<E: ModuleError>(error: &E) -> String {
    code(error).to_string()
}

fn general(error: GeneralError) -> String {
    Failure::from(error).code().to_string()
}

/// Two customers, the first with money.
async fn pair(daily: i64) -> (World, Customer, Customer) {
    let world = World::new(daily).await;
    let alice = Customer::join(&world, "Alpha", "739214").await;
    let bob = Customer::join(&world, "Beta", "582937").await;
    alice.fund(&world, FUNDS).await;
    (world, alice, bob)
}

async fn quote(world: &World, from: &Customer, to: &Customer, units: i64) -> MovementQuote {
    from.quote(world, &to.number, units).await.unwrap()
}

async fn ready(world: &World, from: &Customer, to: &Customer, units: i64) -> Ready {
    let quote = quote(world, from, to, units).await;
    from.approve(world, &quote, from.pin).await.unwrap()
}

fn reason(movement: &Movement) -> Option<&str> {
    movement.reason.as_ref().map(kit_contract::Code::as_str)
}

fn booked(world: &World) -> i64 {
    world.count("ledger.journal")
}

// Verifies: PRF-004, MOV-051 (S).
#[tokio::test(flavor = "multi_thread")]
async fn three_wrong_pins_start_a_waiting_time_that_refuses_the_right_one() {
    let (world, alice, bob) = pair(DAILY).await;
    let funding = booked(&world);
    let quote = quote(&world, &alice, &bob, 1_000).await;
    let wrong = of(&IdentityError::PinWrong { attempts_left: 0 });
    for _ in 0..3 {
        let refused = alice.approve(&world, &quote, "000111").await;
        assert_eq!(refused.map(|_| ()).map_err(code_of), Err(wrong.clone()));
    }
    let waiting = of(&IdentityError::PinWait {
        after: std::time::Duration::ZERO,
    });
    let right = alice.approve(&world, &quote, alice.pin).await;
    assert_eq!(right.map(|_| ()).map_err(code_of), Err(waiting.clone()));
    // A request layer that claims an approval gets the same answer from the engine's own check.
    let claimed = alice.prepare(&world, &quote, alice.pin).await;
    let forced = alice.submit(&world, &claimed).await;
    assert_eq!(forced.map_err(code_of).unwrap_err(), waiting);
    assert_eq!(world.count("movement.movement"), 0);
    assert_eq!(booked(&world), funding);
    world.assert_consistent(&[(&alice, FUNDS), (&bob, 0)]).await;
}

// Verifies: PRF-004, PRF-015 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_claimed_approval_with_a_wrong_pin_stores_no_movement() {
    let (world, alice, bob) = pair(DAILY).await;
    let quote = quote(&world, &alice, &bob, 1_000).await;
    let claimed = alice.prepare(&world, &quote, "000111").await;
    let refused = alice.submit(&world, &claimed).await.map_err(code_of);
    let wrong = of(&IdentityError::PinWrong { attempts_left: 0 });
    assert_eq!(refused.unwrap_err(), wrong);
    assert_eq!(world.count("movement.movement"), 0);
    world.assert_consistent(&[(&alice, FUNDS), (&bob, 0)]).await;
}

// Verifies: MOV-011, PRF-007. Example: PRF-007/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_same_request_twice_at_once_pays_once() {
    let (world, alice, bob) = pair(DAILY).await;
    let funding = booked(&world);
    let ready = ready(&world, &alice, &bob, 1_000).await;
    let (one, two) = tokio::join!(alice.submit(&world, &ready), alice.submit(&world, &ready));
    let answered: Vec<Movement> = [one, two].into_iter().filter_map(Result::ok).collect();
    assert!(!answered.is_empty(), "nobody was answered");
    // What one of them could not be told, it learns by asking again.
    let again = alice.submit(&world, &ready).await.unwrap();
    assert_eq!(again.state, MovementState::Completed);
    for movement in &answered {
        assert_eq!(movement.movement_id, again.movement_id);
    }
    assert_eq!(booked(&world), funding + 1);
    // The same approval and quote under another key carry no second payment.
    let mut second = ready.clone();
    second.key = world.key();
    let refused = alice.submit(&world, &second).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(booked(&world), funding + 1);
    world.assert_consistent(&[(&alice, FUNDS), (&bob, 0)]).await;
}

// Verifies: MOV-013, MOV-015 (F).
#[tokio::test(flavor = "multi_thread")]
async fn of_payments_side_by_side_only_as_many_pass_as_the_limit_holds() {
    let (world, alice, bob) = pair(10_000).await;
    let mut prepared = Vec::new();
    for _ in 0..5 {
        prepared.push(ready(&world, &alice, &bob, 4_000).await);
    }
    let asked = prepared.iter().map(|one| alice.submit(&world, one));
    let answers = all(asked.collect()).await;
    let answers: Vec<Movement> = answers.into_iter().map(Result::unwrap).collect();
    let count = |state| answers.iter().filter(|one| one.state == state).count();
    assert_eq!(count(MovementState::Completed), 2);
    assert_eq!(count(MovementState::Refused), 3);
    let reasons: Vec<_> = answers.iter().filter_map(reason).collect();
    assert!(
        reasons.windows(2).all(|two| two[0] == two[1]),
        "{reasons:?}"
    );
    // What still fits to the last unit passes, and one unit more does not even get a quote.
    let over = alice.quote(&world, &bob.number, 2_001).await;
    let over = over.map(|_| ()).map_err(code_of);
    assert_eq!(Some(over.unwrap_err().as_str()), reasons.first().copied());
    let last = ready(&world, &alice, &bob, 2_000).await;
    let last = alice.submit(&world, &last).await.unwrap();
    assert_eq!(last.state, MovementState::Completed);
    world.assert_consistent(&[(&alice, FUNDS), (&bob, 0)]).await;
}

// Verifies: PRF-004, MOV-013 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_removed_or_an_access_blocked_after_the_approval_pays_nothing() {
    let (world, alice, bob) = pair(DAILY).await;
    bob.fund(&world, FUNDS).await;
    let funding = booked(&world);
    let of_alice = ready(&world, &alice, &bob, 1_000).await;
    let of_bob = ready(&world, &bob, &alice, 1_000).await;
    alice.remove_phone(&world).await;
    bob.block(&world).await;
    let refused = general(GeneralError::ApprovalRequired);
    for (who, request) in [(&alice, &of_alice), (&bob, &of_bob)] {
        let answer = who.submit(&world, request).await.map_err(code_of);
        assert_eq!(answer.unwrap_err(), refused);
    }
    assert_eq!(world.count("movement.movement"), 0);
    assert_eq!(booked(&world), funding);
    world
        .assert_consistent(&[(&alice, FUNDS), (&bob, FUNDS)])
        .await;
}

// Verifies: MOV-013 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_restricted_party_neither_pays_nor_is_paid() {
    let (world, alice, bob) = pair(DAILY).await;
    let carol = Customer::join(&world, "Gamma", "418265").await;
    carol.fund(&world, FUNDS).await;
    let funding = booked(&world);
    let to_bob = ready(&world, &alice, &bob, 1_000).await;
    let from_carol = ready(&world, &carol, &alice, 1_000).await;
    restrict(&world, bob.party).await;
    restrict(&world, carol.party).await;
    let unpaid = alice.submit(&world, &to_bob).await.map_err(code_of);
    assert_eq!(
        unpaid.unwrap_err(),
        of(&MovementError::DestinationNotUsable)
    );
    let unsent = carol.submit(&world, &from_carol).await.unwrap();
    assert_eq!(unsent.state, MovementState::Refused);
    assert_eq!(
        reason(&unsent),
        Some(of(&MovementError::SourceNotUsable).as_str())
    );
    assert_eq!(booked(&world), funding);
    let all = [(&alice, FUNDS), (&bob, 0), (&carol, FUNDS)];
    world.assert_consistent(&all).await;
}

// Verifies: MOV-012, MOV-015, MOV-061. Example: MOV-015/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_program_killed_between_any_two_steps_pays_once() {
    let (mut world, alice, bob) = pair(DAILY).await;
    let funding = booked(&world);
    // After the PIN service has said yes, before anything is stored.
    let first = ready(&world, &alice, &bob, 500).await;
    world.die_after_pin();
    assert!(alice.submit(&world, &first).await.is_err());
    assert_eq!(world.count("movement.movement"), 0);
    world.restart();
    let done = alice.submit(&world, &first).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    let mut boundaries = 0;
    for nth in 1.. {
        let quote = quote(&world, &alice, &bob, 1_000 + i64::from(nth)).await;
        world.restart();
        let ready = alice.approve(&world, &quote, alice.pin).await.unwrap();
        world.restart();
        world.engine.stop_at(nth);
        let stopped = alice.submit(&world, &ready).await.is_err();
        world.restart();
        let mut job = world.context(&world.engine_db, "movement");
        world
            .engine
            .resume(&mut job, i64::MAX / 2, 10)
            .await
            .unwrap();
        let done = alice.submit(&world, &ready).await.unwrap();
        assert_eq!(done.state, MovementState::Completed, "boundary {nth}");
        world.assert_consistent(&[(&alice, FUNDS), (&bob, 0)]).await;
        if !stopped {
            break;
        }
        boundaries = nth;
    }
    assert!(boundaries >= 5, "{boundaries}");
    let paid = i64::from(boundaries) + 2;
    assert_eq!(booked(&world), funding + paid);
    assert_eq!(world.count("movement.movement"), paid);
}

// Verifies: IDN-054, MOV-014 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stored_payment_of_a_payer_who_has_ended_since_pays_nothing() {
    let (mut world, alice, bob) = pair(DAILY).await;
    let carol = Customer::join(&world, "Gamma", "418265").await;
    let dora = Customer::join(&world, "Delta", "926471").await;
    carol.fund(&world, FUNDS).await;
    dora.fund(&world, FUNDS).await;
    let funding = booked(&world);
    for (who, units) in [(&alice, 1_000), (&carol, 1_001), (&dora, 1_002)] {
        let request = ready(&world, who, &bob, units).await;
        world.engine.stop_at(1);
        assert!(who.submit(&world, &request).await.is_err());
        world.engine.stop_at(0);
    }
    alice.sign_out(&world).await;
    carol.remove_phone(&world).await;
    dora.block(&world).await;
    // While identity says nothing, all of them wait.
    world.deaf.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut job = world.context(&world.engine_db, "movement");
    assert!(world.engine.resume(&mut job, i64::MAX, 10).await.is_err());
    let states = "SELECT string_agg(state || coalesce(' ' || reason, ''), ',' ORDER BY amount) \
         FROM movement.movement";
    assert_eq!(world.db.ask(states).trim(), "received,received,received");
    // A program that was started again goes on where the stream was left.
    world.deaf.store(false, std::sync::atomic::Ordering::SeqCst);
    world.restart();
    let mut job = world.context(&world.engine_db, "movement");
    world.engine.resume(&mut job, i64::MAX, 10).await.unwrap();
    let signed_out = kit_errors::codes::identity::Identity::SIGNED_OUT.code();
    let blocked = of(&IdentityError::AccessBlocked);
    let expected = format!("refused {signed_out},refused {signed_out},refused {blocked}");
    assert_eq!(world.db.ask(states).trim(), expected);
    assert_eq!(booked(&world), funding);
    let all = [(&alice, FUNDS), (&bob, 0), (&carol, FUNDS), (&dora, FUNDS)];
    world.assert_consistent(&all).await;
}

// Verifies: WAL-041, MOV-052. Example: WAL-041/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_joint_wallet_is_read_as_it_is_and_pays_with_both_confirmations() {
    let (world, alice, bob) = pair(DAILY).await;
    let carol = Customer::join(&world, "Gamma", "418265").await;
    let mut joint = alice.clone();
    joint.wallet = open_joint(&world, alice.party, bob.party).await;
    joint.fund(&world, FUNDS).await;
    let quote = joint.quote_to(&world, carol.wallet, 1_000).await.unwrap();
    assert_eq!(
        quote.second_person.as_ref().map(|one| one.approvers),
        Some(1)
    );
    let request = joint.approve(&world, &quote, joint.pin).await.unwrap();
    let waiting = joint.submit(&world, &request).await.unwrap();
    assert_eq!(waiting.state, MovementState::AwaitingApproval);
    assert_eq!(carol.available(&world).await, 0);
    let done = bob.confirm(&world, &request, &waiting).await;
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(carol.available(&world).await, 1_000);
    assert_eq!(world.count("movement.approval"), 1);
}
