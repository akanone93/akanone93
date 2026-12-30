// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Everything that is refused, and what a refusal leaves behind: no money, no hold, no counter.

use std::sync::atomic::Ordering;

use kit_contract::{Hash, UuidText};
use kit_db::Cause;
use movement::{Fault, MovementError, MovementState, SubmitRequest, op};
use wallets::{WalletRestrictionSide, WalletRestrictionSource};

use crate::world::{Person, World, code, key, money, rules};

async fn pair(world: &World) -> (Person, Person) {
    (world.person(100_000).await, world.person(0).await)
}

fn is(result: &Result<movement::Movement, Fault>, wanted: &MovementError) -> bool {
    matches!(result, Err(Fault::Refused(error)) if error == wanted)
}

// Verifies: MOV-003 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_quote_serves_once_and_only_its_person_until_it_ends() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let thief = world.person(100_000).await;
    let stolen = world.submit(&thief, &quote, key(1), false).await;
    assert!(is(&stolen, &MovementError::QuoteExpired), "{stolen:?}");
    let other_phone = Person {
        device: thief.device,
        ..alice.clone()
    };
    let other = world.submit(&other_phone, &quote, key(2), false).await;
    assert!(is(&other, &MovementError::QuoteExpired), "{other:?}");
    let other_session = Person {
        session: thief.session,
        ..alice.clone()
    };
    let other = world.submit(&other_session, &quote, key(3), false).await;
    assert!(is(&other, &MovementError::QuoteExpired), "{other:?}");
    assert_eq!(world.count("movement.movement"), "0");

    let (a, b) = tokio::join!(
        world.submit(&alice, &quote, key(4), true),
        world.submit(&alice, &quote, key(5), true),
    );
    let (done, refused) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(done.unwrap().state, MovementState::Completed);
    assert!(is(&refused, &MovementError::QuoteExpired), "{refused:?}");

    let late = world.quote(&alice, bob.wallet, 2_000).await.unwrap();
    world.clock.set(late.expires_at);
    let expired = world.submit(&alice, &late, key(6), false).await;
    assert!(is(&expired, &MovementError::QuoteExpired), "{expired:?}");
    assert_eq!(world.count("movement.movement"), "1");
    world.consistent();
}

// Verifies: MOV-010, MOV-051 (S).
#[tokio::test(flavor = "multi_thread")]
async fn only_the_approval_of_exactly_this_quote_moves_money() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let first = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let second = world.quote(&alice, bob.wallet, 90_000).await.unwrap();
    let (of_first, act) = world.seen(&first);
    let request = |quote: &movement::MovementQuote| SubmitRequest {
        quote_id: quote.quote_id,
        proofs: Vec::new(),
        confirm_duplicate: false,
        note_ref: None,
    };
    let attempt = async |approval: Option<(&Hash, &str)>, of_key: UuidText| {
        let admitted = world.admitted::<op::Submit>(&alice, approval, of_key)?;
        Ok::<_, kit_errors::GeneralError>(
            world
                .engine
                .submit(&mut world.context(), &admitted, request(&second))
                .await,
        )
    };
    // No approval at all does not even pass the declaration.
    assert!(!matches!(attempt(None, key(1)).await, Ok(Ok(_))));
    // The approval of the small payment for the large one, and another act.
    for (approval, of_key) in [
        ((&of_first, act.as_str()), key(2)),
        ((&world.seen(&second).0, "payment_own"), key(3)),
    ] {
        let answer = attempt(Some(approval), of_key).await.unwrap();
        assert!(
            matches!(answer, Err(Fault::Refused(MovementError::ApprovalInvalid))),
            "{answer:?}"
        );
    }
    assert_eq!(world.count("movement.movement"), "0");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    world.consistent();
}

// Verifies: MOV-051 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_payee_whose_name_changed_is_not_paid() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    {
        let mut facts = world.outside.wallets.lock().unwrap();
        facts.get_mut(&bob.wallet.to_bytes()).unwrap().name = "Somebody else".to_owned();
    }
    let done = world.submit(&alice, &quote, key(1), false).await.unwrap();
    assert_eq!(done.state, MovementState::Refused);
    assert_eq!(done.reason, Some(code("WLT-1114")));
    assert_eq!(world.available(alice.wallet).await, 100_000);
    world.consistent();
}

// Verifies: MOV-002. Example: MOV-002/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_fee_does_not_change_the_quote() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let [dearer, _] = rules(600, 100_000_000);
    world
        .outside
        .rules
        .lock()
        .unwrap()
        .insert("p2p_transfer", dearer);
    let done = world.submit(&alice, &quote, key(1), false).await.unwrap();
    assert_eq!(done.total, Some(money(1_575)));
    assert_eq!(world.available(alice.wallet).await, 100_000 - 1_575);
    world.consistent();
}

// Verifies: MOV-013. Example: MOV-013/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_limit_refuses_before_screening_and_funds() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 50_000).await.unwrap();
    let [strict, _] = rules(500, 10_000);
    world
        .outside
        .rules
        .lock()
        .unwrap()
        .insert("p2p_transfer", strict);
    let done = world.submit(&alice, &quote, key(1), false).await.unwrap();
    assert_eq!(done.state, MovementState::Refused);
    let reason = done.reason.unwrap();
    assert!(reason.as_str().starts_with("WLT-12"), "{reason}");
    assert_eq!(world.outside.screened.load(Ordering::SeqCst), 0);
    assert_eq!(world.available(alice.wallet).await, 100_000);
    world.consistent();
}

// Verifies: MOV-014 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_screening_that_refuses_or_cannot_answer_stops_the_movement() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    for (answer, amount) in [(1, 1_000), (2, 2_000)] {
        let quote = world.quote(&alice, bob.wallet, amount).await.unwrap();
        world.outside.screen.store(answer, Ordering::SeqCst);
        let done = world
            .submit(&alice, &quote, key(answer.into()), false)
            .await
            .unwrap();
        assert_eq!(done.state, MovementState::Refused);
    }
    // Refused movements take nothing from the daily limit and reserve nothing.
    assert_eq!(world.count("pricing.reservations"), "0");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    world.consistent();
}

// Verifies: MOV-005 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_second_equal_payment_needs_a_confirmation() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    world.pay(&alice, bob.wallet, 1_000).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    assert_eq!(quote.warnings, vec![code("possible_duplicate")]);
    let unconfirmed = world.submit(&alice, &quote, key(1), false).await;
    assert!(
        matches!(
            unconfirmed,
            Err(Fault::Refused(MovementError::DuplicateSuspected { .. }))
        ),
        "{unconfirmed:?}"
    );
    let confirmed = world.submit(&alice, &quote, key(2), true).await.unwrap();
    assert_eq!(confirmed.state, MovementState::Completed);
    world.consistent();
}

// Verifies: MOV-013, MOV-015 (F).
#[tokio::test(flavor = "multi_thread")]
async fn of_two_payments_of_the_last_unit_one_is_made() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let carol = world.person(0).await;
    for round in 0..5_u32 {
        let alice = world.person(1_575).await;
        let first = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        let second = world.quote(&alice, carol.wallet, 1_000).await.unwrap();
        let (a, b) = tokio::join!(
            world.submit(&alice, &first, key(10 + round), false),
            world.submit(&alice, &second, key(20 + round), false),
        );
        let states = [a.unwrap().state, b.unwrap().state];
        assert!(states.contains(&MovementState::Completed), "{states:?}");
        assert!(states.contains(&MovementState::Refused), "{states:?}");
        assert_eq!(world.available(alice.wallet).await, 0);
    }
    world.consistent();
}

pub(crate) async fn restrict(
    world: &World,
    wallet: kit_ids::WalletId,
    side: WalletRestrictionSide,
) {
    let restriction = wallets::Restriction {
        id: key(900_000 + world.next()),
        wallet_id: wallet,
        source: WalletRestrictionSource::Staff,
        side,
        amount: None,
        reason_code: code("check"),
        reason_class: code("under_review"),
        order_ref: Some(code("case-1")),
        ends_at: None,
        review_on: Some(
            world
                .db
                .ask("SELECT (current_date + 30)::text")
                .trim()
                .to_owned(),
        ),
        set_by: "stf_one".to_owned(),
    };
    world
        .context()
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world.wallets.restrict(tx, &restriction).await
        })
        .await
        .unwrap();
}

// Verifies: MOV-013 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_restriction_after_the_quote_is_found_at_submission() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    for (wallet, side) in [
        (alice.wallet, WalletRestrictionSide::Outgoing),
        (bob.wallet, WalletRestrictionSide::Incoming),
    ] {
        let payer = world.person(10_000).await;
        let quote = world.quote(&payer, bob.wallet, 1_000).await.unwrap();
        let restricted = if wallet == alice.wallet {
            payer.wallet
        } else {
            wallet
        };
        restrict(&world, restricted, side).await;
        let done = world
            .submit(&payer, &quote, key(world.next()), true)
            .await
            .unwrap();
        assert_eq!(done.state, MovementState::Refused);
        assert_eq!(world.available(payer.wallet).await, 10_000);
    }
    world.consistent();
}

// Verifies: MOV-013, MOV-015 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_restriction_at_the_same_moment_comes_wholly_before_or_after() {
    let world = World::new().await;
    let bob = world.person(0).await;
    for round in 0..5_u32 {
        let alice = world.person(10_000).await;
        let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        let (done, ()) = tokio::join!(
            world.submit(&alice, &quote, key(30 + round), true),
            restrict(&world, alice.wallet, WalletRestrictionSide::Outgoing),
        );
        let done = done.unwrap();
        let left = if done.state == MovementState::Completed {
            10_000 - 1_575
        } else {
            10_000
        };
        assert_eq!(world.available(alice.wallet).await, left);
    }
    world.consistent();
}

// Verifies: MOV-002, MOV-016, MOV-017, MOV-051 (S).
#[tokio::test(flavor = "multi_thread")]
async fn not_even_the_owner_of_the_tables_changes_a_final_movement() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    world.pay(&alice, bob.wallet, 1_000).await;
    for change in [
        "UPDATE movement.movement SET state = 'refused', reason = 'WLT-1117'",
        "UPDATE movement.movement SET amount = amount + 1",
        "UPDATE movement.movement SET destination_party = party",
    ] {
        let answer = world.db.psql("postgres", &[change]);
        let message = answer.unwrap_err();
        assert!(message.contains("does not change"), "{message}");
    }
    // The role that serves requests has no right to write at all.
    let answer = world.db.psql(
        "postgres",
        &[
            "SET ROLE movement_write",
            "UPDATE movement.movement SET fee = 0",
        ],
    );
    assert!(answer.unwrap_err().contains("permission denied"));
    // What was approved stays: the quote and the approval of the movement.
    let approved = [
        "UPDATE movement.quote SET amount = amount + 1, total = total + 1",
        "UPDATE movement.quote SET content_hash = sha256('x')",
        "UPDATE movement.quote SET destination = gen_random_uuid()",
        "DELETE FROM movement.quote",
        "UPDATE movement.movement SET approval_hash = sha256('x')",
        "UPDATE movement.movement SET approval_id = gen_random_uuid()",
    ];
    for change in approved {
        let as_role = world
            .db
            .psql("postgres", &["SET ROLE movement_write", change]);
        let message = as_role.unwrap_err();
        assert!(message.contains("permission denied"), "{change}: {message}");
        let as_owner = world.db.psql("postgres", &[change]);
        assert!(as_owner.is_err(), "{change}");
    }
    assert_eq!(world.available(bob.wallet).await, 1_000);
}

// Verifies: MOV-013, MOV-015 (F).
#[tokio::test(flavor = "multi_thread")]
async fn of_two_payments_of_the_last_unit_of_a_limit_one_is_made() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let first = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let second = world.quote(&alice, bob.wallet, 1_001).await.unwrap();
    let [strict, _] = rules(500, 1_500);
    world
        .outside
        .rules
        .lock()
        .unwrap()
        .insert("p2p_transfer", strict);
    let (a, b) = tokio::join!(
        world.submit(&alice, &first, key(1), false),
        world.submit(&alice, &second, key(2), false),
    );
    let states = [a.unwrap().state, b.unwrap().state];
    assert!(states.contains(&MovementState::Completed), "{states:?}");
    assert!(states.contains(&MovementState::Refused), "{states:?}");
    assert_eq!(world.count("pricing.reservations"), "1");
    world.consistent();
}

// Verifies: MOV-016 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_the_diagram_lacks_is_refused_by_the_table() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    world.engine.stop_at(1);
    let stopped = world.submit(&alice, &quote, key(1), false).await;
    assert!(matches!(stopped, Err(Fault::Stopped)), "{stopped:?}");
    let answer = world.db.psql(
        "postgres",
        &["UPDATE movement.movement SET state = 'completed', final_ms = 1"],
    );
    let message = answer.unwrap_err();
    assert!(message.contains("no such change of state"), "{message}");
}

// Verifies: VER-005, MOV-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_quote_from_a_source_that_cannot_serve_is_refused() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quoted = async |who: &Person, to| world.quote(who, to, 1_000).await;
    let refused = |answer: Result<movement::MovementQuote, Fault>, wanted: MovementError| {
        assert!(
            matches!(&answer, Err(Fault::Refused(error)) if *error == wanted),
            "{answer:?}"
        );
    };
    // WLT-1104: source and destination are one wallet.
    refused(
        quoted(&alice, alice.wallet).await,
        MovementError::SameEndpoint,
    );
    // WLT-1105: the source is the wallet of somebody else.
    let claimed = Person {
        wallet: bob.wallet,
        ..alice.clone()
    };
    let third = world.person(0).await;
    refused(
        quoted(&claimed, third.wallet).await,
        MovementError::SourceNotUsable,
    );
    assert_eq!(world.count("movement.movement"), "0");
}
