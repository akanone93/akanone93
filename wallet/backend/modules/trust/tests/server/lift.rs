// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keeping, taking back and lifting a stop: the attacks.

use kit_contract::{Caller, Strength};
use trust::{Enforcer, PhoneStanding, TrustLiftWay, TrustStopState};

use crate::calls::nothing;
use crate::world::{
    OTHER, OWNER, PERSON, PHONE, PHONE_2, Who, World, at, evidence_of, party, signed_out,
};

fn lifts(world: &World) -> usize {
    world.stub.state().proofs.len()
}

// Verifies: TRS-019. Example: TRS-019/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_cooling_or_quiet_phone_neither_lifts_nor_takes_back() {
    let world = World::new().await;
    world.stop().await;
    let old = world.stub.state().standing.unwrap();
    for (standing, refusal) in [
        (
            Some(PhoneStanding {
                registered_at: at("2029-01-01T00:00:00.000Z"),
                ..old
            }),
            "WLT-2404",
        ),
        (
            Some(PhoneStanding {
                cooling_off: true,
                ..old
            }),
            "WLT-2404",
        ),
        (Some(PhoneStanding { quiet: true, ..old }), "WLT-2404"),
        (None, "WLT-0010"),
    ] {
        world.stub.state().standing = standing;
        assert_eq!(world.lift(OWNER.plus(1)).await.unwrap_err(), refusal);
        assert_eq!(world.keep(OWNER.plus(2), true).await.unwrap_err(), refusal);
        assert_eq!(world.state(), "active");
    }
    assert_eq!(lifts(&world), 0);
}

// Verifies: TRS-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_lift_needs_the_evidence_of_this_person_for_this_stop_once() {
    let world = World::new().await;
    world.stop().await;
    assert_eq!(world.lift(OWNER).await.unwrap_err(), "WLT-0012");
    assert_eq!(
        world.lift(OWNER.approving(1)).await.unwrap_err(),
        "WLT-0012"
    );
    for (confirms, refusal) in [(Some(false), "WLT-0012"), (None, "WLT-0010")] {
        world.stub.state().confirms = confirms;
        assert_eq!(world.lift(OWNER.plus(2)).await.unwrap_err(), refusal);
    }
    let asked = world.stub.state().asked.last().cloned().unwrap();
    assert_eq!(
        (asked.person, asked.party, asked.stop_no),
        (party(PERSON), party(PERSON), 1)
    );
    world.stub.state().confirms = Some(true);
    // Another person finds no stop of this one.
    let another = Who {
        party: Some(OTHER),
        ..OWNER
    };
    assert_eq!(world.lift(another.plus(3)).await.unwrap_err(), "WLT-2401");
    assert_eq!(world.state(), "active");
    // One confirmation serves once, also after the stop was kept.
    assert_eq!(
        world.lift(OWNER.plus(4)).await.unwrap().state,
        TrustStopState::Lifting
    );
    assert_eq!(world.lift(OWNER.plus(5)).await.unwrap_err(), "WLT-2403");
    world.keep(OWNER, false).await.unwrap();
    assert_eq!(world.lift(OWNER.plus(4)).await.unwrap_err(), "WLT-0012");
    assert_eq!(lifts(&world), 0);
}

// Verifies: TRS-017, TRS-018. Example: TRS-012/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_lift_waits_and_then_hands_the_evidence_unchanged_to_risk_and_watch() {
    let world = World::new().await;
    world.stop().await;
    let lifting = world.lift(OWNER.plus(1)).await.unwrap();
    let wait = lifting.lift_at.unwrap().unix_millis() - lifting.stopped_at.unwrap().unix_millis();
    assert!((14_400_000..14_460_000).contains(&wait), "{wait}");
    assert!(world.events().ends_with("trust.stopLiftRequested.v1"));
    assert_eq!(world.resume().await, 0);
    assert_eq!(lifts(&world), 0, "nothing is lifted before its time");
    world.pass_time();
    world.resume().await;
    assert_eq!(world.state(), "none");
    assert!(world.events().ends_with("trust.emergencyStopLifted.v1"));
    let proofs = world.stub.state().proofs.clone();
    assert_eq!(proofs.len(), 2);
    for (_, proof) in &proofs {
        let (person, device, approval) = evidence_of(proof);
        assert_eq!(person, Some(party(PERSON)));
        assert_eq!(device.unwrap().to_string(), PHONE);
        assert!(approval.unwrap().to_string().ends_with("0001"));
        assert_eq!(proof.content.as_deref(), Some("ab".repeat(32).as_str()));
        assert_eq!(proof.strength, Some(Strength::ApprovePlus));
        assert_eq!(proof.way, TrustLiftWay::OwnPhone);
    }
}

// Verifies: TRS-012, TRS-018. Example: TRS-012/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_stop_or_a_new_one_ends_the_lift_without_a_sign_in() {
    let world = World::new().await;
    world.stop().await;
    for (number, keeper) in [(1, true), (2, false)] {
        world.lift(OWNER.plus(number)).await.unwrap();
        let stop = if keeper {
            world.keep(signed_out(), false).await.unwrap()
        } else {
            world
                .set_as(signed_out(), nothing())
                .await
                .unwrap()
                .stop
                .unwrap()
        };
        assert_eq!(stop.state, TrustStopState::Active);
        world.pass_time();
        world.resume().await;
        assert_eq!(world.state(), "active");
    }
    assert_eq!(lifts(&world), 0);
}

// Verifies: TRS-017. Example: TRS-017/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_lift_needs_the_yes_of_risk_and_watch() {
    let world = World::new().await;
    world.stop().await;
    world.stub.state().watch = None;
    assert_eq!(
        world.lift_by_staff(true).await.unwrap().state,
        TrustStopState::Lifting
    );
    world.pass_time();
    world.resume().await;
    assert_eq!(world.state(), "lifting", "no answer is no yes");
    world.stub.state().watch = Some(false);
    world.stub.state().log.clear();
    world.pass_time();
    world.resume().await;
    assert_eq!(world.state(), "active");
    let log = world.stub.state().log.clone();
    let refused = log.iter().position(|l| l == "lift Watch").unwrap();
    assert!(
        log[refused..].contains(&"payments".to_owned()),
        "stopped again: {log:?}"
    );
    world.stub.state().watch = Some(true);
    world.pass_time();
    assert_eq!(
        world.lift_by_staff(true).await.unwrap().state,
        TrustStopState::None
    );
    assert!(
        world
            .stub
            .state()
            .proofs
            .iter()
            .any(|(e, p)| *e == Enforcer::Watch && p.staff.is_some_and(|(a, b)| a != b))
    );
}

// Verifies: TRS-017.
#[tokio::test(flavor = "multi_thread")]
async fn staff_lift_only_with_two_signatures() {
    let world = World::new().await;
    world.stop().await;
    assert_eq!(world.lift_by_staff(false).await.unwrap_err(), "WLT-0012");
    assert_eq!(world.state(), "active");
    assert_eq!(
        world.lift_by_staff(true).await.unwrap().state,
        TrustStopState::None
    );
    assert_eq!(world.lift_by_staff(true).await.unwrap_err(), "WLT-2401");
}

// Verifies: TRS-012, TRS-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_the_moment_the_lift_acts_is_sent_again_after_it() {
    let world = World::new().await;
    world.stop().await;
    world.lift(OWNER.plus(1)).await.unwrap();
    world.pass_time();
    world.stub.state().pause = true;
    world.stub.state().log.clear();
    let racing = async {
        world.stub.paused.notified().await;
        // The stop arrives while risk is being told to lift: it is saved, not confirmed.
        let refused = world.set_as(OWNER, nothing()).await.unwrap_err();
        world.stub.release.notify_one();
        refused
    };
    let (refused, _) = tokio::join!(racing, world.resume());
    assert_eq!(refused, "WLT-2400");
    assert_eq!(world.state(), "active");
    world.due();
    world.resume().await;
    assert!(
        world
            .steps()
            .starts_with("cards:done exits:done message:done payments:done")
    );
    let log = world.stub.state().log.clone();
    let lifted = log.iter().rposition(|l| l.starts_with("lift")).unwrap();
    assert!(log[lifted..].contains(&"payments".to_owned()), "{log:?}");
    assert!(log[lifted..].contains(&"exits".to_owned()), "{log:?}");
    assert!(!world.events().contains("Lifted"));
}

// Verifies: TRS-019, TRS-014.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_phone_that_set_the_stop_takes_it_back_and_only_in_time() {
    let world = World::new().await;
    world.stop().await;
    assert_eq!(world.keep(OWNER, true).await.unwrap_err(), "WLT-0012");
    let other = OWNER.on(PHONE_2).plus(1);
    // A finger on the phone is not enough (ADR W-0022).
    let weak = world.keep(OWNER.approving(9), true).await.unwrap_err();
    assert_eq!(weak, "WLT-0012");
    assert_eq!(world.keep(other, true).await.unwrap_err(), "WLT-2402");
    // Keeping never ends a stop, whatever is shown with it.
    let kept = world.keep(OWNER.approving(2), false).await.unwrap();
    assert_eq!(kept.state, TrustStopState::Active);
    let back = world.keep(OWNER.plus(3), true).await.unwrap();
    assert_eq!(back.state, TrustStopState::None);
    assert!(
        world
            .stub
            .state()
            .proofs
            .iter()
            .all(|(_, p)| p.way == TrustLiftWay::Undo)
    );
    assert_eq!(world.keep(OWNER, false).await.unwrap_err(), "WLT-2401");

    world.stop().await;
    world.force(
        "protection",
        "UPDATE trust.protection SET undo_until = now() - interval '1 s'",
    );
    assert_eq!(
        world.keep(OWNER.plus(4), true).await.unwrap_err(),
        "WLT-2402"
    );
    assert_eq!(world.state(), "active");
}

// Verifies: TRS-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_face_check_lifts_at_once_only_when_identity_says_yes() {
    let world = World::new().await;
    world.stop().await;
    for (face, refusal) in [(Some(false), "WLT-0012"), (None, "WLT-0010")] {
        world.stub.state().face = face;
        let done = world.lift_with(OWNER.plus(1), Some("face-1")).await;
        assert_eq!(done.unwrap_err(), refusal);
    }
    world.stub.state().face = Some(true);
    let done = world
        .lift_with(OWNER.plus(1), Some("face-1"))
        .await
        .unwrap();
    assert_eq!(done.state, TrustStopState::None);
}

// Verifies: TRS-080.
#[tokio::test(flavor = "multi_thread")]
async fn the_stop_of_somebody_else_is_neither_read_nor_lifted() {
    let world = World::new().await;
    world.stop().await;
    let another = Who {
        party: Some(OTHER),
        ..OWNER
    };
    let business = Who {
        role: Caller::Business,
        ..another
    };
    for who in [another, business] {
        let admitted =
            crate::world::person::<trust::op::GetEmergencyStop>(who, crate::world::key()).unwrap();
        let request = trust::GetEmergencyStopRequest {
            party_id: Some(party(PERSON)),
        };
        let mut ctx = world.context();
        let read = trust::TrustApi::get_emergency_stop(&world.module, &mut ctx, &admitted, request);
        let refused = read.await.unwrap_err();
        assert_eq!(crate::world::halted(refused.pass().into()), "WLT-0004");
    }
    let named = trust::SetEmergencyStopRequest {
        party_id: Some(party(PERSON)),
        ..nothing()
    };
    assert_eq!(world.set_as(another, named).await.unwrap_err(), "WLT-0004");
}
