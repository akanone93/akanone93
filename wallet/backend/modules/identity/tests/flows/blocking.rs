// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A block at the same moment as a sign-in, a renewal and a registration, in both orders, and
//! an access that is only for reading.

use std::sync::Arc;

use identity::{BlockAccessRequest, IdentityAccessState, IdentityError as E};
use identity::{UnblockAccessRequest, op};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Code};
use kit_ids::PartyId;

use crate::newphone::{count, finish, joining, module_error, with_pin};
use crate::phone::{begin, complete, finger, trusted};
use crate::sessions::{renew, sign_in};
use crate::world::{Held, PARTY, World};

pub(crate) async fn block(world: &World) -> IdentityAccessState {
    let admitted = admitted::<op::BlockAccess>(Caller::Staff).unwrap();
    let request = BlockAccessRequest {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        reason_code: Code::parse("stolen").unwrap(),
        read_until: None,
    };
    let mut context = world.context();
    let answer = world.sign_in.block_access(&mut context, &admitted, request);
    answer.await.unwrap().access.state
}

fn nothing_left(world: &World) {
    let running = "session WHERE state IN ('active', 'locked')";
    assert_eq!(count(world, running), "0");
}

fn hold(world: &World) -> Arc<Held> {
    let held = Arc::new(Held::default());
    *world.answers.held.lock().unwrap() = Some(held.clone());
    held
}

// Verifies: IDN-056.
#[tokio::test]
async fn a_block_during_a_sign_in_and_after_it_leaves_no_session() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let held = hold(&world);
    let evidence = finger(&phone.approval_key, session, until);
    let (answer, state) = tokio::join!(complete(&world, session, evidence), async {
        held.asked.notified().await;
        let state = block(&world).await;
        held.go.notify_one();
        state
    });
    assert_eq!(state, IdentityAccessState::Blocked);
    assert_eq!(module_error(answer), E::AccessBlocked);
    nothing_left(&world);

    // The other order, after staff lifted the block.
    unblock(&world).await;
    *world.answers.held.lock().unwrap() = None;
    let session = sign_in(&world, &phone).await;
    assert_eq!(block(&world).await, IdentityAccessState::Blocked);
    assert_eq!(block(&world).await, IdentityAccessState::Blocked);
    nothing_left(&world);
    assert!(renew(&world, session, &phone.phone_key).await.is_err());
    let (again, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, again, until);
    assert_eq!(
        module_error(complete(&world, again, evidence).await),
        E::AccessBlocked
    );
    nothing_left(&world);
}

pub(crate) async fn unblock(world: &World) {
    let admitted = admitted::<op::UnblockAccess>(Caller::Staff).unwrap();
    let request = UnblockAccessRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        reason_code: Code::parse("false_alarm").unwrap(),
        device_ids: Vec::new(),
    };
    let mut context = world.context();
    let answer = world
        .sign_in
        .unblock_access(&mut context, &admitted, request);
    assert_eq!(
        answer.await.unwrap().access.state,
        IdentityAccessState::Open
    );
}

// Verifies: IDN-056.
#[tokio::test]
async fn a_block_during_a_renewal_wins() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let held = hold(&world);
    let (renewed, _) = tokio::join!(renew(&world, session, &phone.phone_key), async {
        held.asked.notified().await;
        let state = block(&world).await;
        held.go.notify_one();
        state
    });
    assert_eq!(module_error(renewed), E::AccessBlocked);
    nothing_left(&world);
}

// Verifies: IDN-056.
#[tokio::test]
async fn a_block_during_a_registration_adds_no_phone_and_no_key() {
    let world = World::new().await;
    trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    let held = hold(&world);
    let (answer, _) = tokio::join!(finish(&world, &joining, None), async {
        held.asked.notified().await;
        let state = block(&world).await;
        held.go.notify_one();
        state
    });
    assert_eq!(module_error(answer), E::AccessBlocked);
    assert_eq!(count(&world, "device"), "1");
    assert_eq!(count(&world, "device_key"), "2");
    nothing_left(&world);
}

// Verifies: IDN-056.
#[tokio::test]
async fn a_block_after_a_registration_ends_its_session() {
    let world = World::new().await;
    trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    finish(&world, &joining, None).await.unwrap();
    block(&world).await;
    nothing_left(&world);
    let start = identity::IdentitySignInStart::DeviceId(joining.registered.device_id);
    let again = world.start(start).await;
    let evidence = finger(
        &joining.keys.approval_key,
        again.session_id,
        again.expires_at,
    );
    let answer = complete(&world, again.session_id, evidence).await;
    assert!(answer.is_err());
    nothing_left(&world);
}

// Verifies: IDN-056.
#[tokio::test]
async fn reading_only_signs_in_but_renews_nothing_and_adds_no_phone() {
    let world = World::new().await;
    let phone = trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    world.write(
        "UPDATE identity.access SET state = 'read_only', read_until = now() + interval '1 day'",
    );
    let session = sign_in(&world, &phone).await;
    assert_eq!(
        module_error(renew(&world, session, &phone.phone_key).await),
        E::AccessBlocked
    );
    assert_eq!(
        module_error(finish(&world, &joining, None).await),
        E::AccessBlocked
    );
    assert_eq!(count(&world, "device"), "1");
}
