// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision of two members of staff about a recovery in review.

use identity::{DecideRecoveryRequest, IdentityError as E, IdentityRecoveryState as State};
use identity::{IdentityReviewDecision, op};
use kit_contract::testing::{OTHER_STAFF, STAFF};
use kit_contract::{Halt, NoStore};
use kit_ids::{ApprovalId, StaffId};
use pin::PinApi;

use crate::phone::trusted;
use crate::recovery::{RID, attempt, branch, look, party, refuses, staff_two, update};
use crate::recovery::{uuid_bytes, written};
use crate::world::World;

const SECOND: &str = "01900000-0000-7000-8000-0000000000a2";

async fn decide<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    approval_id: ApprovalId,
    (first, second): (&str, &str),
    decision: IdentityReviewDecision,
) -> Result<(), Halt<E>> {
    let admitted = staff_two::<op::DecideRecovery>(first, second);
    let request = DecideRecoveryRequest {
        approval_id,
        decision,
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .decide_recovery(&mut context, &admitted, request)
        .await;
    done.map(drop)
}

/// A recovery of a person whom staff had blocked, with its confirmation, in review.
fn in_review<P: PinApi<Store = NoStore>>(world: &World<P>) -> ApprovalId {
    world.write(&format!(
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'staff', reason = 'x'
         WHERE party_id = '{}'",
        party()
    ));
    written(world, RID, "blocked_access", "14 days").unwrap();
    let confirmed =
        branch(RID).replacen("gen_random_uuid()", &format!("'{}'", staff_uuid(STAFF)), 1);
    attempt(world, &confirmed).unwrap();
    let ready = update(RID, "state = 'ready'");
    refuses(world, &ready, "WC003: two members of staff must allow it");
    attempt(world, &update(RID, "state = 'review'")).unwrap();
    refuses(world, &ready, "WC003: two members of staff must allow it");
    ApprovalId::from_bytes(uuid_bytes(RID)).unwrap()
}

fn staff_uuid(id: &str) -> String {
    let bytes = StaffId::parse(id).unwrap().to_bytes();
    crate::world::hex(&bytes)
}

const THIRD: &str = "stf_01jv000000e00800000000000m";
const FOURTH: &str = "stf_01jv000000e00800000000000n";

// Verifies: IDN-102.
#[tokio::test]
async fn two_others_decide_what_staff_had_blocked() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let id = in_review(&world);
    let allow = IdentityReviewDecision::Allow;
    for pair in [(STAFF, THIRD), (THIRD, STAFF)] {
        let same = decide(&world, id, pair, allow).await;
        assert!(matches!(same, Err(Halt::Module(E::SamePerson))), "{same:?}");
    }
    // The database says the same to whoever writes.
    refuses(
        &world,
        &format!(
            "INSERT INTO identity.recovery_review (recovery_id, decider, second, allowed)
             VALUES ('{RID}', '{}', gen_random_uuid(), true)",
            staff_uuid(STAFF)
        ),
        "WC003: who started or confirmed does not decide",
    );
    refuses(
        &world,
        &format!(
            "INSERT INTO identity.recovery_review (recovery_id, decider, second, allowed)
             VALUES ('{RID}', '{SECOND}', '{SECOND}', true)"
        ),
        "23514",
    );
    // Without a clear answer of risk nothing moves.
    *world.answers.risk.lock().unwrap() = None;
    let silent = decide(&world, id, (THIRD, FOURTH), allow).await;
    assert!(silent.is_err());
    assert_eq!(look(&world, id).await.state, State::Review);
    *world.answers.risk.lock().unwrap() = Some("allow");
    decide(&world, id, (THIRD, FOURTH), allow).await.unwrap();
    assert_eq!(look(&world, id).await.state, State::Ready);
    let again = decide(&world, id, (THIRD, OTHER_STAFF), allow).await;
    assert!(matches!(again, Err(Halt::Module(E::RecoveryNotPossible))));
}

// Verifies: IDN-102.
#[tokio::test]
async fn a_refusal_of_staff_is_final() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let id = in_review(&world);
    let refuse = IdentityReviewDecision::Refuse;
    decide(&world, id, (THIRD, FOURTH), refuse).await.unwrap();
    let shown = look(&world, id).await;
    assert_eq!(shown.state, State::Refused);
    assert_eq!(shown.end_reason.unwrap().as_str(), "review");
}
