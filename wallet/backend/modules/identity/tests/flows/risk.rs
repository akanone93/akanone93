// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answers of `risk` at each moment of §4.9: silence, a late answer and an unknown word
//! are never `allow`.

use core::time::Duration;

use identity::{IdentityError as E, IdentityLevel, IdentityPlanned, IdentityPlannedChange};
use identity::{PrepareApprovalRequest, PrepareApprovalResponse, RiskMoment, op};
use kit_contract::{Base64, Code, Halt};
use kit_ids::SessionId;
use pin_fake::PinFake;

use crate::newphone::{count, finish, joining, module_error, with_pin};
use crate::phone::{Phone, active, begin, complete, finger, row_id, trusted};
use crate::pin::{pin_service, script, sealed};
use crate::recovery::look;
use crate::recovery_wait::{confirmed, lost_phone};
use crate::sessions::{asked, sign_in};
use crate::world::{PARTY, World};

/// Every way in which `risk` gives no answer: nothing, another word, and too late.
const NO_ANSWER: [(Option<&str>, Option<u64>); 4] = [
    (None, None),
    (Some("maybe"), None),
    (Some("ALLOW"), None),
    (Some("allow"), Some(400)),
];

fn says<P: Send + Sync>(world: &World<P>, (said, after): (Option<&'static str>, Option<u64>)) {
    *world.answers.risk.lock().unwrap() = said;
    *world.answers.risk_late.lock().unwrap() = after.map(Duration::from_millis);
}

fn challenged(answer: Result<identity::CompleteSignInResponse, Halt<E>>) {
    let error = module_error(answer);
    assert!(matches!(error, E::MoreProofNeeded { .. }), "{error:?}");
}

// Verifies: IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_answer_a_sign_in_needs_a_second_proof_of_another_kind() {
    for answer in NO_ANSWER.into_iter().chain([(Some("challenge"), None)]) {
        let (service, keys) = pin_service();
        let empty = World::new().await;
        let phone = trusted(&empty);
        let (session, until) = begin(&empty).await;
        let script = script(&phone, &service, (session, until), empty.now());
        let world = empty.again(PinFake::new(&script).unwrap(), keys);
        says(&world, answer);
        let weak = finger(&phone.approval_key, session, until);
        challenged(complete(&world, session, weak.clone()).await);
        // The same proof again does not count, also when `risk` allows now.
        says(&world, (Some("allow"), None));
        challenged(complete(&world, session, weak.clone()).await);
        // It is of no use for another session either.
        let (other, _) = begin(&world).await;
        let moved = complete(&world, other, weak).await;
        assert_eq!(module_error(moved), E::ProofInvalid);
        assert_eq!(active(&world), "0", "{answer:?}");
        // A second challenge counts as `allow`.
        says(&world, answer);
        let second = sealed(&phone.phone_key, session, until);
        complete(&world, session, second).await.unwrap();
        assert_eq!(active(&world), "1");
    }
}

// Verifies: IDN-122.
#[tokio::test]
async fn a_hold_or_a_refusal_ends_the_sign_in() {
    for word in ["hold", "refuse"] {
        let world = World::new().await;
        let phone = trusted(&world);
        let (session, until) = begin(&world).await;
        says(&world, (Some(word), None));
        let evidence = finger(&phone.approval_key, session, until);
        let refused = complete(&world, session, evidence).await;
        assert_eq!(module_error(refused), E::RefusedByCheck);
        assert_eq!(count(&world, "session WHERE end_reason = 'risk'"), "1");
        let noted = "signal WHERE kind = 'sign_in_failed' AND code = 'WLT-1351'";
        assert_eq!(count(&world, noted), "1");
        let asked = world.answers.asked.lock().unwrap().clone();
        assert_eq!(asked[0].moment, RiskMoment::SignIn);
        assert_eq!(asked[0].subject, session.to_string());
        assert_eq!(asked[0].methods, ["device"]);
        assert!(asked[0].phone_since.is_some());
    }
}

// Verifies: IDN-122.
#[tokio::test]
async fn the_database_opens_no_challenged_sign_in_with_the_same_proof() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    says(&world, (None, None));
    challenged(complete(&world, session, finger(&phone.approval_key, session, until)).await);
    let id = row_id(&session.to_string());
    let activate = |way: &str| {
        world.attempt(&format!(
            "UPDATE identity.session SET state = 'active', way = '{way}', key = '{}',
             signed_in_at = now(), sign_in_evidence = 'e', phone = NULL WHERE id = '{id}'",
            phone.phone_key.thumbprint()
        ))
    };
    let refused = activate("device").unwrap_err();
    assert!(refused.contains("another proof is needed"), "{refused}");
    activate("pin").unwrap();
}

// Verifies: IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_phone_is_trusted_only_on_a_clear_allow() {
    let held = [(Some("hold"), None)];
    let all = NO_ANSWER.into_iter().chain([(Some("challenge"), None)]);
    for answer in all.chain(held).chain([(Some("refuse"), None)]) {
        let world = World::new().await;
        trusted(&world);
        let joining = joining(&world).await;
        let world = with_pin(world, &joining);
        says(&world, answer);
        let error = module_error(finish(&world, &joining, None).await);
        match answer.0 {
            Some("hold") => assert_eq!(error, E::UnderReview),
            Some("refuse") => assert_eq!(error, E::RefusedByCheck),
            _ => assert!(matches!(error, E::MoreProofNeeded { .. }), "{error:?}"),
        }
        assert_eq!(count(&world, "device"), "1", "{answer:?}");
        let jobs = "kit_jobs WHERE name = 'identity.RecoveryReview'";
        let queued = if answer.0 == Some("hold") { "1" } else { "0" };
        assert_eq!(count(&world, jobs), queued);
        let refused = answer.0 == Some("refuse");
        let pending = if refused { "0" } else { "1" };
        assert_eq!(count(&world, "pending_phone"), pending);
        let asked = world.answers.asked.lock().unwrap().clone();
        assert!(asked.iter().any(|q| q.moment == RiskMoment::NewDevice));
    }
}

// Verifies: IDN-122, IDN-102.
#[tokio::test(flavor = "multi_thread")]
async fn a_recovery_without_an_answer_never_gets_ready_by_itself() {
    let all = NO_ANSWER.into_iter().chain([(Some("challenge"), None)]);
    for answer in all.chain([(Some("hold"), None)]) {
        let crate::recovery_pin::Recovering { world, .. } =
            crate::recovery_pin::recovering(identity::Settings::default()).await;
        let _phone = trusted(&world);
        let (id, session, _) = lost_phone(&world).await;
        confirmed(&world, id);
        says(&world, answer);
        let face = crate::newphone::face();
        crate::newphone::add_proof(&world, session, face)
            .await
            .unwrap();
        let held = format!(
            "recovery WHERE needs_review AND id = '{}'",
            row_id(&id.to_string())
        );
        let found = world
            .db
            .ask(&format!("SELECT count(*) FROM identity.{held}"));
        assert_eq!(found, "1", "{answer:?}");
        let state = look(&world, id).await.state;
        assert_ne!(state, identity::IdentityRecoveryState::Ready);
    }
}

async fn prepare(
    world: &World,
    phone: &Phone,
    session: SessionId,
) -> Result<PrepareApprovalResponse, Halt<E>> {
    let admitted = asked::<op::PrepareApproval>(session, PARTY, &phone.phone_key);
    let change = IdentityPlannedChange {
        operation: Code::parse("movement.Submit").unwrap(),
        request: Base64::parse("e30=").unwrap(),
    };
    let request = PrepareApprovalRequest {
        planned: IdentityPlanned::Change(change),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    sign_in
        .prepare_approval(&mut context, &admitted, request)
        .await
}

// Verifies: IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_prepared_approval_gets_what_the_answer_of_its_moment_says() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let rows = [
        (RiskMoment::NewPayee, false),
        (RiskMoment::CardOnline, false),
        (RiskMoment::PhoneChange, true),
        (RiskMoment::LimitChange, true),
    ];
    let mut in_review = 0;
    for (moment, holds) in rows {
        *world.answers.question.lock().unwrap() = Some(moment);
        for answer in NO_ANSWER {
            says(&world, answer);
            let prepared = prepare(&world, &phone, session).await;
            if holds {
                assert_eq!(module_error(prepared), E::UnderReview, "{moment:?}");
                in_review += 1;
            } else {
                assert_eq!(prepared.unwrap().level, IdentityLevel::ApprovePlus);
            }
        }
        says(&world, (Some("hold"), None));
        let held = module_error(prepare(&world, &phone, session).await);
        if holds {
            assert_eq!(held, E::UnderReview);
            in_review += 1;
        } else {
            assert_eq!(held, E::RefusedByCheck);
        }
        says(&world, (Some("challenge"), None));
        let prepared = prepare(&world, &phone, session).await.unwrap();
        assert_eq!(prepared.level, IdentityLevel::ApprovePlus);
        says(&world, (Some("refuse"), None));
        let refused = module_error(prepare(&world, &phone, session).await);
        assert_eq!(refused, E::RefusedByCheck);
        says(&world, (Some("allow"), None));
        let prepared = prepare(&world, &phone, session).await.unwrap();
        assert_eq!(prepared.level, IdentityLevel::Approve);
    }
    let review = "approval_state WHERE state = 'review'";
    assert_eq!(count(&world, review), in_review.to_string());
    // No plain statement leads from a review to a use.
    for state in ["open", "granted", "used"] {
        let refused = world.attempt(&format!(
            "INSERT INTO identity.approval_state (approval_id, state)
             SELECT approval_id, '{state}' FROM identity.approval_state
             WHERE state = 'review' LIMIT 1"
        ));
        let refused = refused.unwrap_err();
        assert!(
            refused.contains("state of an approval refused"),
            "{refused}"
        );
    }
}
