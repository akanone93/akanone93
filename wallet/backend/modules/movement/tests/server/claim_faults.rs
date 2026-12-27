// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What still counts of the sender and of the claimant once money waits, the limits of the
//! claimant, and claim, end of the lifetime and cancellation side by side.

use std::time::Duration;

use kit_contract::Hash;
use kit_ids::{BusinessDate, Instant, SessionId};
use movement::{Fault, Gone, MovementError, MovementState};

use crate::claims::{Sent, sent};
use crate::outside::rules_with;

fn phone_key() -> Hash {
    Hash::parse(&"ab".repeat(32)).unwrap()
}

// Verifies: IDN-054, TRF-026. With the reservation the sender has done their part: a session (S).
// or a key of theirs that has ended since holds no claim back.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_or_key_of_the_sender_that_ended_holds_no_claim_back() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let bob = sent.claimant().await;
    world.outside.end_of(Gone::Session(sent.alice.session));
    let taken = sent.take(&bob, &waits, 30_000).await.unwrap();
    assert_eq!(taken.state, MovementState::Completed);
    assert_eq!(world.available(bob.wallet).await, 30_000);
}

// Verifies: IDN-054, MOV-102. A claimant who is blocked, or whose session or key has ended, (S).
// takes nothing; the money keeps waiting for them.
#[tokio::test(flavor = "multi_thread")]
async fn a_claimant_who_has_ended_takes_nothing() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let mut bob = sent.claimant().await;
    let blocked = sent.claimant().await;
    world.outside.end_of(Gone::Person(blocked.party));
    world.outside.end_of(Gone::Session(bob.session));
    for who in [&blocked, &bob] {
        let refused = sent.take(who, &waits, 30_000).await;
        assert!(matches!(refused, Err(Fault::Ended(_))), "{refused:?}");
        assert_eq!(world.available(who.wallet).await, 0);
    }
    assert_eq!(world.state_of(&waits), "awaiting_approval");
    assert_eq!(sent.journals(&waits), 1);
    bob.session = SessionId::new(&*world.clock, &*world.random);
    world.outside.end_of(Gone::Key(phone_key()));
    let refused = sent.take(&bob, &waits, 30_000).await;
    assert!(matches!(refused, Err(Fault::Ended(_))), "{refused:?}");
    assert_eq!(sent.journals(&waits), 1);
}

// Verifies: MOV-102, TRF-026. What a claimant receives counts towards their limits (I).
#[tokio::test(flavor = "multi_thread")]
async fn what_is_claimed_counts_for_the_limits_of_the_claimant() {
    let sent = sent().await;
    let world = &sent.world;
    let [rules, _] = rules_with(500, 100_000_000, Some(50_000));
    let by_type = &world.outside.rules;
    by_type.lock().unwrap().insert("claim_transfer", rules);
    let first = sent.waits(30_000).await;
    let second = sent.waits(25_000).await;
    let bob = sent.claimant().await;
    sent.take(&bob, &first, 30_000).await.unwrap();
    let above = sent.take(&bob, &second, 25_000).await;
    assert!(matches!(above, Err(Fault::Pricing(_))), "{above:?}");
    assert_eq!(world.available(bob.wallet).await, 30_000);
    // The sender's reservations: confirmed for the claimed one, still reserved for the other.
    let of_sender = "SELECT count(*) FROM pricing.reservations AS r \
         JOIN movement.movement AS m ON m.id = r.movement_id WHERE r.state = 'confirmed'";
    assert_eq!(world.number(of_sender), 1);
    assert_eq!(world.state_of(&second), "awaiting_approval");
    assert_eq!(sent.journals(&second), 1);
}

fn end_of_claim(sent: &Sent, of: &movement::Movement) -> i64 {
    let id = crate::sea::uuid(of.movement_id);
    sent.world.number(&format!(
        "SELECT until_ms FROM movement.claim WHERE movement_id = '{id}'"
    ))
}

async fn moved(sent: &Sent, to: i64) {
    let at = Instant::from_unix_millis(to).unwrap().to_string();
    let day = BusinessDate::parse(&at[..10]).unwrap();
    sent.world.at(&at);
    sent.world.turn_day(&day.to_string()).await;
}

// Verifies: MOV-102, TRF-025. Example: MOV-102/a. A claim, a cancellation and the end of the (F).
// lifetime, side by side and again and again: one journal more and never two, and no money
// appears or is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn claim_cancellation_and_expiry_side_by_side_end_in_exactly_one() {
    let sent = sent().await;
    let world = &sent.world;
    let wall = || kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let started = wall();
    let bob = sent.claimant().await;
    let (mut rounds, mut claimed) = (0_i64, 0_i64);
    while rounds < 4 || wall() - started < 20_000 {
        let waits = sent.waits(1_000).await;
        let until = end_of_claim(&sent, &waits);
        // Every other round the end lies ahead of the claim; else it has just passed.
        moved(&sent, until - 1 + rounds % 2).await;
        let ends = async {
            tokio::time::sleep(Duration::from_millis(rounds.unsigned_abs() % 7)).await;
            moved(&sent, until).await;
            world.work().await;
        };
        let (taken, cancelled, ()) =
            tokio::join!(sent.take(&bob, &waits, 1_000), sent.cancel(&waits), ends);
        world.work().await;
        let state = world.state_of(&waits);
        assert!(
            ["completed", "cancelled", "expired"].contains(&state.as_str()),
            "{state}"
        );
        assert_eq!(taken.is_ok(), state == "completed", "{taken:?}");
        assert_eq!(cancelled.is_ok(), state == "cancelled", "{cancelled:?}");
        assert_eq!(sent.journals(&waits), 2);
        claimed += i64::from(state == "completed");
        rounds += 1;
    }
    assert_eq!(world.available(bob.wallet).await, claimed * 1_000);
    // The charges of a claim that nobody took come back.
    let paid = claimed * (1_000 + 575);
    assert_eq!(world.available(sent.alice.wallet).await, 1_000_000 - paid);
    world.consistent();
    let late = sent.take(&bob, &sent.waits(1_000).await, 999).await;
    assert!(!matches!(
        late,
        Err(Fault::Refused(MovementError::TypeNotAvailable))
    ));
}
