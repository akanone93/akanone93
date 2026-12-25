// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Setting a stop, its steps and their repeats.

use std::sync::Arc;

use kit_contract::{Caller, Channel};
use tokio::sync::Barrier;
use trust::{ServiceLevel, StepDone, TrustStep, TrustStepState, TrustStopBy, TrustStopState};

use crate::calls::nothing;
use crate::world::{OTHER, OWNER, PERSON, PHONE_2, Who, World, module, party, signed_out};

// Verifies: TRS-010, TRS-012, TRS-021, TRS-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_starts_payments_and_exits_together_and_a_second_request_changes_nothing() {
    let world = World::new().await;
    // Payments and exits answer only when both are under way.
    world.stub.state().together = Some(Arc::new(Barrier::new(2)));
    let stop = world.stop().await;
    assert_eq!(stop.state, TrustStopState::Active);
    assert_eq!(stop.stop_by, Some(TrustStopBy::Person));
    assert_eq!(stop.order_id.unwrap(), crate::world::order().id);
    assert!(
        stop.undo_until.is_some(),
        "the phone that set it can take it back"
    );
    assert!(stop.steps.iter().all(|s| s.state == TrustStepState::Done));
    assert_eq!(world.events(), "trust.emergencyStopSet.v1");
    let session = world
        .stub
        .state()
        .orders
        .iter()
        .find(|o| o.step == TrustStep::Sessions)
        .and_then(|o| o.keep_session);
    assert!(session.is_some(), "every session but this one ends");

    world.stub.state().together = None;
    let again = world
        .set_as(OWNER.on(PHONE_2), nothing())
        .await
        .unwrap()
        .stop
        .unwrap();
    assert_eq!(again.stopped_at, stop.stopped_at);
    assert_eq!(again.undo_until, None, "another phone cannot take it back");
    assert_eq!(world.events(), "trust.emergencyStopSet.v1");
    assert_eq!(world.stub.state().log.len(), 5);
}

// Verifies: TRS-011. Example: TRS-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_step_is_repeated_and_holds_no_other_up() {
    let world = World::new().await;
    world
        .stub
        .state()
        .silent
        .insert((Some(party(PERSON)), "cards"));
    let stop = world.stop().await;
    let cards = stop
        .steps
        .iter()
        .find(|s| s.step == TrustStep::Cards)
        .unwrap();
    assert_eq!(cards.state, TrustStepState::Repeating);
    assert_eq!(
        world.steps(),
        "cards:repeating exits:done message:done payments:done sessions:done waiting:done"
    );
    // The stop of another person is complete while the first still waits.
    world.due();
    let other = Who {
        party: Some(OTHER),
        ..OWNER
    };
    world.set_as(other, nothing()).await.unwrap();
    assert_eq!(
        world.ask("SELECT count(*) FROM trust.stop_step WHERE state = 'repeating'"),
        "1"
    );

    // After the return of cards, a new start of the program finishes it without a further action.
    world.stub.state().silent.clear();
    world.due();
    let restarted = World {
        module: module(&world.stub),
        ..world
    };
    assert_eq!(restarted.resume().await, 1);
    assert_eq!(
        restarted.ask("SELECT count(*) FROM trust.stop_step WHERE state = 'repeating'"),
        "0"
    );
}

// Verifies: TRS-011.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_never_tried_goes_first() {
    let world = World::new().await;
    world.stub.state().silent.insert((None, "cards"));
    world.stop().await;
    world.force(
        "stop_step",
        "UPDATE trust.stop_step SET count = 9, next_at = now() - interval '1 h'
        WHERE state = 'repeating'",
    );
    let other = Who {
        party: Some(OTHER),
        ..OWNER
    };
    world.set_as(other, nothing()).await.unwrap();
    world.force(
        "stop_step",
        "UPDATE trust.stop_step SET next_at = now() WHERE count = 1
        AND state = 'repeating'",
    );
    let first = world.ask(
        "SELECT p.party_id FROM trust.stop_step AS s JOIN trust.protection AS p USING (party_id)
         WHERE s.state = 'repeating' ORDER BY s.count, s.next_at LIMIT 1",
    );
    assert!(first.ends_with("10"), "{first}");
}

// Verifies: TRS-010, TRS-011.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_is_not_confirmed_without_payments_and_exits_and_stays_saved() {
    let world = World::new().await;
    for (step, answer) in [
        ("exits", StepDone::Done),
        ("exits", StepDone::NotNeeded),
        ("payments", StepDone::NotNeeded),
    ] {
        world.reset();
        world.stub.state().answers.clear();
        world.stub.state().answers.insert(step, answer);
        let refused = world.set_as(OWNER, nothing()).await.unwrap_err();
        assert_eq!(refused, "WLT-2400", "{step}");
        assert_eq!(world.state(), "active");
        assert!(world.steps().contains(&format!("{step}:repeating")));
    }
    // A second request succeeds with the present state.
    let again = world.set_as(OWNER, nothing()).await.unwrap().stop.unwrap();
    assert_eq!(again.state, TrustStopState::Active);
}

// Verifies: TRS-011, TRS-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_is_saved_though_no_part_answers_and_is_finished_later() {
    let world = World::new().await;
    {
        let mut state = world.stub.state();
        state.settings = None;
        state.level = None;
        for step in ["payments", "exits", "sessions", "cards", "waiting"] {
            state.silent.insert((None, step));
        }
    }
    let refused = world.set_as(signed_out(), nothing()).await.unwrap_err();
    assert_eq!(refused, "WLT-2400");
    assert_eq!(world.state(), "active");
    world.stub.state().silent.clear();
    world.due();
    assert_eq!(world.resume().await, 5);
    assert!(!world.steps().contains("repeating"));
}

// Verifies: TRS-084, TRS-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_and_keeping_work_at_every_service_level_and_a_lift_does_not() {
    let world = World::new().await;
    let ussd = Who {
        channel: Channel::Ussd,
        phone: None,
        ..signed_out()
    };
    world.set_as(ussd, nothing()).await.unwrap();
    for (level, refusal) in [
        (Some(ServiceLevel::Safe), "WLT-0017"),
        (Some(ServiceLevel::ReadOnly), "WLT-0017"),
        (Some(ServiceLevel::Closed), "WLT-0017"),
        (None, "WLT-0010"),
    ] {
        world.stub.state().level = level;
        world.set_as(OWNER, nothing()).await.unwrap();
        world.keep(OWNER, false).await.unwrap();
        assert_eq!(world.lift(OWNER.plus(1)).await.unwrap_err(), refusal);
        assert_eq!(world.lift_by_staff(true).await.unwrap_err(), refusal);
        assert_eq!(world.state(), "active");
    }
}

// Verifies: TRS-081.
#[tokio::test(flavor = "multi_thread")]
async fn a_flood_of_stops_from_one_source_is_refused_and_reported() {
    let world = World::new().await;
    let agent = Who {
        role: Caller::Agent,
        ..crate::calls::stranger()
    };
    for _ in 0..5 {
        world
            .set_as(agent, crate::calls::with_code("+251900000000", "00000000"))
            .await
            .unwrap();
    }
    let request = crate::calls::with_data("1990-01-02", "4711");
    assert_eq!(
        world.set_as(agent, request.clone()).await.unwrap_err(),
        "WLT-2405"
    );
    assert_eq!(world.stub.state().floods, ["198.51.100.7"]);
    assert_eq!(world.state(), "");
    world.stub.state().source = Some("198.51.100.8".to_owned());
    world.set_as(agent, request.clone()).await.unwrap();
    assert_eq!(world.state(), "active");
    // Without a known source nothing can be counted, so nothing is taken.
    world.stub.state().source = None;
    assert_eq!(world.set_as(agent, request).await.unwrap_err(), "WLT-2405");
    // The own signed phone is not counted.
    for _ in 0..7 {
        world.set_as(OWNER, nothing()).await.unwrap();
    }
}

// Verifies: TRS-081, TRS-022.
#[tokio::test(flavor = "multi_thread")]
async fn staff_stop_for_a_customer_up_to_the_limit() {
    let world = World::new().await;
    let request = trust::SetEmergencyStopRequest {
        party_id: Some(party(PERSON)),
        ..nothing()
    };
    let mut codes = Vec::new();
    for _ in 0..6 {
        let admitted = crate::world::staff("wallet.trust.stop", false).unwrap();
        let mut ctx = world.context();
        let done = trust::TrustApi::set_emergency_stop(
            &world.module,
            &mut ctx,
            &admitted,
            request.clone(),
        );
        codes.push(match done.await {
            Ok(answer) => {
                let stop = answer.stop.unwrap();
                assert_eq!(stop.stop_by, Some(TrustStopBy::Staff));
                assert_eq!(stop.undo_until, None);
                String::new()
            }
            Err(refused) => crate::world::halt(refused),
        });
    }
    assert_eq!(codes, ["", "", "", "", "", "WLT-2405"]);
}
