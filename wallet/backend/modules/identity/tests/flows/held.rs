// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps that `risk` holds, released or refused by those who decide recoveries.

use identity::{DecideRecoveryRequest, IdentityError as E, IdentityReviewDecision as Decision};
use identity::{IdentityPath, op};
use kit_contract::Halt;
use kit_ids::{ApprovalId, StaffId};

use crate::approvals::{prepare, ready};
use crate::newphone::{count, finish, joining, joining_with, module_error, with_pins};
use crate::phone::{Phone, trusted};
use crate::recovery::staff_two;
use crate::recovery_review::{FOURTH as SECOND, THIRD as FIRST};
use crate::world::World;

const LIMIT: &str = "movement.Submit";

fn says(world: &World, answered: &'static str) {
    *world.answers.risk.lock().unwrap() = Some(answered);
}

async fn decide(world: &World, decision: Decision) -> Result<(), Halt<E>> {
    let item = world.db.ask(
        "SELECT encode(uuid_send(i.id), 'hex') FROM identity.held_item AS i
         WHERE NOT EXISTS (SELECT FROM identity.held_decision AS d WHERE d.item_id = i.id)
         UNION ALL SELECT encode(uuid_send(item_id), 'hex') FROM identity.held_decision
         LIMIT 1",
    );
    let item = ApprovalId::from_bytes(crate::world::bytes_of(&item)).unwrap();
    let admitted = staff_two::<op::DecideRecovery>(FIRST, SECOND);
    let request = DecideRecoveryRequest {
        approval_id: item,
        decision,
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .decide_recovery(&mut context, &admitted, request);
    done.await.map(drop)
}

// Verifies: IDN-102, IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_change_is_released_by_two_for_one_new_try() {
    let (world, phone, session) = ready().await;
    *world.answers.question.lock().unwrap() = Some(identity::RiskMoment::LimitChange);
    says(&world, "hold");
    let tried = || prepare(&world, &phone, session, LIMIT);
    assert_eq!(module_error(tried().await), E::UnderReview);
    assert_eq!(module_error(tried().await), E::UnderReview);
    assert_eq!(count(&world, "held_item"), "1");
    // Neither of the two may be the person or a relative, also where that is not known.
    let staff = StaffId::parse(SECOND).unwrap();
    for related in [Some(vec![staff]), None] {
        *world.answers.related.lock().unwrap() = related;
        let refused = decide(&world, Decision::Allow).await;
        assert_eq!(module_error(refused), E::SamePerson);
    }
    assert_eq!(count(&world, "held_decision"), "0");
    *world.answers.related.lock().unwrap() = Some(Vec::new());
    decide(&world, Decision::Allow).await.unwrap();
    assert!(decide(&world, Decision::Refuse).await.is_err());
    // Nothing was opened by the release; the person confirms anew, once.
    assert_eq!(count(&world, "approval_state WHERE state = 'granted'"), "0");
    tried().await.unwrap();
    assert_eq!(module_error(tried().await), E::UnderReview);
}

// Verifies: IDN-102, IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_staff_holds_also_when_the_step_is_tried_again() {
    let (world, phone, session) = ready().await;
    *world.answers.question.lock().unwrap() = Some(identity::RiskMoment::LimitChange);
    says(&world, "hold");
    let tried = || prepare(&world, &phone, session, LIMIT);
    assert_eq!(module_error(tried().await), E::UnderReview);
    decide(&world, Decision::Refuse).await.unwrap();
    assert_eq!(module_error(tried().await), E::RefusedByCheck);
    assert_eq!(count(&world, "held_use"), "0");
}

// Verifies: IDN-102, IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_released_phone_gets_in_with_a_new_sign_in() {
    let world = World::new().await;
    trusted(&world);
    let first = joining(&world).await;
    let again = Phone {
        phone_key: first.keys.phone_key.clone(),
        approval_key: first.keys.approval_key.clone(),
    };
    let second = joining_with(&world, again).await;
    let world = with_pins(world, &[&first, &second]);
    says(&world, "hold");
    assert_eq!(
        module_error(finish(&world, &first, None).await),
        E::UnderReview
    );
    decide(&world, Decision::Allow).await.unwrap();
    let answer = finish(&world, &second, None).await.unwrap();
    assert_eq!(answer.session.path, IdentityPath::NewDevice);
    assert_eq!(count(&world, "held_use"), "1");
}
