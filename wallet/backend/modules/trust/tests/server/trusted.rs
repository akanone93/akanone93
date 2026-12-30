// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Trusted persons under attack.

use trust::{TrustAlso, TrustApi, TrustRelation, TrustRelationState, op};

use crate::people::{FOURTH, THIRD, of, scope};
use crate::world::{ADULT, OTHER, OWNER, World, halt, key, party, person};

// Verifies: TRS-031.
#[tokio::test(flavor = "multi_thread")]
async fn only_another_verified_adult_becomes_a_trusted_person() {
    let world = World::new().await;
    let not_possible = Err::<TrustRelation, _>("WLT-2410".to_owned());
    let own = world
        .invite(OWNER.plus(1), scope(crate::world::PERSON, 1))
        .await;
    assert_eq!(own, not_possible);
    let company = trust::PartyStanding {
        person: false,
        ..ADULT
    };
    let minor = trust::PartyStanding {
        minor: true,
        ..ADULT
    };
    let unverified = trust::PartyStanding { level: 1, ..ADULT };
    let restricted = trust::PartyStanding {
        restricted: true,
        ..ADULT
    };
    for standing in [company, minor, unverified, restricted] {
        let entry = (party(OTHER), Some(standing));
        world.stub.state().parties.extend([entry]);
        let found = world.invite(OWNER.plus(1), scope(OTHER, 1)).await;
        assert_eq!(found, not_possible, "{standing:?}");
    }
    // No answer is no yes: of the register, of the settings, of identity.
    world.stub.state().parties.insert(party(OTHER), None);
    let silent = world.invite(OWNER.plus(1), scope(OTHER, 1)).await;
    assert_eq!(silent, Err("WLT-0010".to_owned()));
    world.stub.restore();
    world.stub.state().confirms_change = Some(false);
    let other_content = world.invite(OWNER.plus(1), scope(OTHER, 1)).await;
    assert_eq!(other_content, Err("WLT-0012".to_owned()));
    world.stub.restore();
    let without = world.invite(OWNER.approving(1), scope(OTHER, 1)).await;
    assert_eq!(without, Err("WLT-0012".to_owned()));
    world.invite(OWNER.plus(2), scope(OTHER, 1)).await.unwrap();
    let again = world.invite(OWNER.plus(3), scope(OTHER, 1)).await;
    assert_eq!(again, not_possible);
    // Two at once with one already: one of them finds the second place taken.
    let (one, two) = tokio::join!(
        world.invite(OWNER.plus(4), scope(THIRD, 1)),
        world.invite(OWNER.plus(5), scope(FOURTH, 1)),
    );
    assert_ne!(one.is_ok(), two.is_ok(), "{one:?} {two:?}");
    assert_eq!(
        world.ask("SELECT count(*) FROM trust.trusted_person WHERE state <> 'ended'"),
        "2"
    );
}

// Verifies: TRS-031, TRS-032.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_invited_person_accepts_and_only_in_time() {
    let world = World::new().await;
    let invited = world
        .invite(OWNER.plus(1), scope(OTHER, 500))
        .await
        .unwrap();
    assert_eq!(invited.state, TrustRelationState::Invited);
    // Neither the person who pays nor anybody else.
    for who in [OWNER.approving(2), of(THIRD).approving(3)] {
        let found = world.answer(who, &invited, true).await;
        assert_eq!(found, Err("WLT-0004".to_owned()));
    }
    let stranger = world.remove(of(THIRD).plus(4), &invited, false).await;
    assert_eq!(stranger, Err("WLT-0004".to_owned()));
    world.stub.state().standing = None;
    let unknown = world.answer(of(OTHER).approving(5), &invited, true).await;
    assert_eq!(unknown, Err("WLT-0010".to_owned()));
    world.stub.restore();
    world.force(
        "trusted_person",
        "UPDATE trust.trusted_person SET invited_at = now() - interval '7 days'",
    );
    let late = world.answer(of(OTHER).approving(6), &invited, true).await;
    assert_eq!(late, Err("WLT-2410".to_owned()));
    world.resume().await;
    assert_eq!(
        world.ask("SELECT ended_why FROM trust.trusted_person"),
        "expired"
    );
    assert_eq!(world.protections().await.trusted_persons, []);
}

// Verifies: TRS-031.
#[tokio::test(flavor = "multi_thread")]
async fn two_acceptances_at_once_do_not_pass_the_limit() {
    let world = World::new().await;
    let one = world.invite(OWNER.plus(1), scope(OTHER, 1)).await.unwrap();
    let two = world
        .invite(of(THIRD).plus(2), scope(OTHER, 1))
        .await
        .unwrap();
    world.stub.state().protective.as_mut().unwrap().trusted_for = 1;
    let (a, b) = tokio::join!(
        world.answer(of(OTHER).approving(3), &one, true),
        world.answer(of(OTHER).approving(4), &two, true),
    );
    let refused = [&a, &b]
        .into_iter()
        .filter(|r| **r == Err("WLT-2410".to_owned()))
        .count();
    assert_eq!(refused, 1, "{a:?} {b:?}");
    assert_eq!(
        world.ask("SELECT count(*) FROM trust.trusted_person WHERE state = 'active'"),
        "1"
    );
}

// Verifies: TRS-030.
// Example: TRS-030/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_looser_scope_waits_and_can_be_withdrawn() {
    let world = World::new().await;
    let active = world.trusted().await;
    assert_eq!(world.last_order().trusted, Some(party(OTHER)));
    let sent = world.stub.state().protections.len();

    let mut higher = scope(OTHER, 900);
    higher.relation_id = Some(active.relation_id);
    let leaving = world.invite(OWNER.plus(3), higher.clone()).await.unwrap();
    assert_eq!(leaving.state, TrustRelationState::Leaving);
    assert_eq!(leaving.above.minor_units(), 500);
    let twice = world.invite(OWNER.plus(4), higher.clone()).await;
    assert_eq!(twice, Err("WLT-2413".to_owned()));
    let twice = world.remove(OWNER.plus(5), &active, false).await;
    assert_eq!(twice, Err("WLT-2413".to_owned()));
    world.resume().await;
    assert_eq!(
        world.stub.state().protections.len(),
        sent,
        "nothing acts yet"
    );

    let kept = world.remove(OWNER.plus(6), &active, true).await.unwrap();
    assert_eq!(kept.state, TrustRelationState::Active);
    world.loosen_time();
    world.resume().await;
    assert_eq!(world.protections().await.trusted_persons, vec![kept]);

    world.invite(OWNER.plus(7), higher).await.unwrap();
    world.loosen_time();
    world.resume().await;
    let now = world.protections().await.trusted_persons;
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].above.minor_units(), 900);
    assert_eq!(now[0].state, TrustRelationState::Active);
    let order = world.last_order();
    assert_eq!(order.above.unwrap().minor_units(), 900);
    assert!(!order.proofs.is_empty(), "risk gets the evidence");
    let late = world.remove(OWNER.plus(8), &active, true).await;
    assert_eq!(late, Err("WLT-2410".to_owned()));

    // A stricter scope acts at once.
    let mut lower = scope(OTHER, 100);
    lower.also = vec![TrustAlso::Abroad];
    lower.relation_id = Some(now[0].relation_id);
    let strict = world.invite(OWNER.plus(9), lower).await.unwrap();
    assert_eq!(strict.above.minor_units(), 100);
    assert_eq!(world.last_order().also, vec![TrustAlso::Abroad]);
}

// Verifies: TRS-030, TRS-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_waits_and_a_new_phone_removes_nothing() {
    let world = World::new().await;
    let active = world.trusted().await;
    world.stub.state().standing.as_mut().unwrap().cooling_off = true;
    let new_phone = world.remove(OWNER.plus(3), &active, false).await;
    assert_eq!(new_phone, Err("WLT-2404".to_owned()));
    world.stub.restore();
    let leaving = world.remove(OWNER.plus(4), &active, false).await.unwrap();
    assert!(leaving.ends_at.is_some());
    world.resume().await;
    assert_eq!(
        world.protections().await.trusted_persons[0].state,
        TrustRelationState::Leaving
    );
    world.loosen_time();
    world.resume().await;
    assert_eq!(world.protections().await.trusted_persons, []);
    let order = world.last_order();
    assert_eq!((order.trusted, order.above), (None, None));
}

// Verifies: TRS-035.
#[tokio::test(flavor = "multi_thread")]
async fn a_resignation_opens_nothing() {
    let world = World::new().await;
    let active = world.trusted().await;
    let by_payer = world.resign(OWNER, &active).await;
    assert_eq!(by_payer, Err("WLT-0004".to_owned()));
    let ended = world.resign(of(OTHER), &active).await.unwrap();
    assert_eq!(ended.state, TrustRelationState::Ended);
    world.loosen_time();
    world.resume().await;
    let held = world.protections().await.trusted_persons;
    assert_eq!(held.len(), 1, "the scope stays");
    world.stub.state().protections.clear();
    // Releasing it is a removal: it waits, and can be taken back.
    world.remove(OWNER.plus(3), &active, false).await.unwrap();
    world.remove(OWNER.plus(4), &active, true).await.unwrap();
    world.loosen_time();
    world.resume().await;
    assert_eq!(world.protections().await.trusted_persons.len(), 1);
    world.remove(OWNER.plus(5), &active, false).await.unwrap();
    world.loosen_time();
    world.resume().await;
    assert_eq!(world.protections().await.trusted_persons, []);
    assert_eq!(world.last_order().trusted, None);
}

// Verifies: ARC-036, TRS-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_invitation_has_one_effect() {
    let world = World::new().await;
    let again = key();
    let admitted = person::<op::InviteTrustedPerson>(OWNER.plus(1), again.clone()).unwrap();
    let mut answers = Vec::new();
    for _ in 0..2 {
        let mut ctx = world.context();
        let done = world
            .module
            .invite_trusted_person(&mut ctx, &admitted, scope(OTHER, 5));
        answers.push(done.await.map_err(halt).unwrap());
    }
    assert_eq!(answers[0], answers[1]);
    let other = person::<op::InviteTrustedPerson>(OWNER.plus(2), again).unwrap();
    let mut ctx = world.context();
    let done = world
        .module
        .invite_trusted_person(&mut ctx, &other, scope(THIRD, 5));
    assert_eq!(
        done.await.map(|_| ()).map_err(halt),
        Err("WLT-0007".to_owned())
    );
    assert_eq!(world.ask("SELECT count(*) FROM trust.trusted_person"), "1");
}
