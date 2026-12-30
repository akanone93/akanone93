// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders and service levels (§4.11): what gives access asks, what takes away does not.

use identity::{BlockAccessRequest, IdentityError as E, IdentityRecoveryState as State};
use identity::{IdentitySessionChoice, RemoveDeviceRequest, ServiceLevel, SignOutRequest};
use identity::{StopState, Stopped, UnblockAccessRequest, op};
use kit_contract::{Caller, Code, Halt};
use kit_ids::{DeviceId, PartyId};

use crate::newphone::{NUMBER, add_proof, count, face, finish, joining, register};
use crate::newphone::{start_by_number, with_pin};
use crate::phone::{Phone, active, begin, complete, finger, trusted};
use crate::recovery::{by_person, look};
use crate::recovery_pin::{Recovering, recovering};
use crate::recovery_wait::{confirmed, lost_phone};
use crate::sessions::{asked, renew, sign_in};
use crate::world::{CLEAR, DEVICE, Held, PARTY, PhoneKey, World};

const STOPPED: Option<StopState> = Some(StopState {
    stopped: Stopped::Full,
    level: ServiceLevel::Normal,
});

fn at(level: ServiceLevel) -> StopState {
    StopState {
        stopped: Stopped::No,
        level,
    }
}

fn says<P: Send + Sync>(world: &World<P>, said: Option<StopState>) {
    *world.answers.stops.lock().unwrap() = said;
}

fn text<T: core::fmt::Debug>(answer: Result<T, Halt<E>>) -> String {
    format!("{:?}", answer.unwrap_err())
}

async fn unblock(world: &World) -> Result<(), String> {
    let request = UnblockAccessRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        reason_code: Code::parse("checked").unwrap(),
        device_ids: Vec::new(),
    };
    let admitted = kit_contract::testing::admitted::<op::UnblockAccess>(Caller::Staff).unwrap();
    let mut context = world.context();
    let done = world
        .sign_in
        .unblock_access(&mut context, &admitted, request)
        .await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

async fn end_own(world: &World, phone: &Phone, session: kit_ids::SessionId) -> Result<(), String> {
    let admitted = asked::<op::EndSession>(session, PARTY, &phone.phone_key);
    let request = identity::EndSessionRequest {
        choice: IdentitySessionChoice::SessionId(session),
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .end_session(&mut context, &admitted, request)
        .await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-124.
// Example: IDN-124/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_order_refuses_every_request_and_only_its_end_opens_again() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    says(&world, STOPPED);
    let refused = renew(&world, session, &phone.phone_key).await;
    let refused = format!("{:?}", refused.unwrap_err());
    assert!(refused.contains("WLT-0018"), "{refused}");
    assert_eq!(
        count(&world, "session WHERE end_reason = 'stop_order'"),
        "1"
    );
    let (next, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, next, until);
    let refused = text(complete(&world, next, evidence).await);
    assert!(refused.contains("WLT-0018"), "{refused}");
    assert_eq!(active(&world), "0");
    world.write("UPDATE identity.access SET state = 'blocked', blocked_by = 'staff'");
    let refused = unblock(&world).await.unwrap_err();
    assert!(refused.contains("WLT-0018"), "{refused}");
    says(&world, None);
    unblock(&world).await.unwrap_err();
    assert_eq!(count(&world, "access WHERE state = 'blocked'"), "1");
    says(&world, Some(CLEAR));
    unblock(&world).await.unwrap();
    // The session that the order ended stays ended.
    let over = renew(&world, session, &phone.phone_key).await.unwrap_err();
    let ordered = matches!(&over, Halt::Module(E::SignedOut { reason })
        if reason.as_str() == "stop_order");
    assert!(ordered, "{over:?}");
}

// Verifies: IDN-124.
#[tokio::test]
async fn without_an_answer_nothing_is_given_and_everything_can_be_taken_away() {
    let world = World::new().await;
    let phone = trusted(&world);
    let ended = sign_in(&world, &phone).await;
    let out = sign_in(&world, &phone).await;
    let removing = sign_in(&world, &phone).await;
    let (waiting, until) = begin(&world).await;
    says(&world, None);
    let evidence = finger(&phone.approval_key, waiting, until);
    assert!(complete(&world, waiting, evidence).await.is_err());
    assert!(renew(&world, out, &phone.phone_key).await.is_err());
    end_own(&world, &phone, ended).await.unwrap();
    let admitted = asked::<op::SignOut>(out, PARTY, &phone.phone_key);
    let mut context = world.context();
    let done = world
        .sign_in
        .sign_out(&mut context, &admitted, SignOutRequest {})
        .await;
    done.unwrap();
    let admitted = asked::<op::RemoveDevice>(removing, PARTY, &phone.phone_key);
    let device_id = DeviceId::parse(DEVICE).unwrap();
    let request = RemoveDeviceRequest { device_id };
    let mut context = world.context();
    let done = world
        .sign_in
        .remove_device(&mut context, &admitted, request)
        .await;
    done.unwrap();
    let request = BlockAccessRequest {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        reason_code: Code::parse("stolen").unwrap(),
        read_until: None,
    };
    let admitted = kit_contract::testing::admitted::<op::BlockAccess>(Caller::Staff).unwrap();
    let mut context = world.context();
    let done = world
        .sign_in
        .block_access(&mut context, &admitted, request)
        .await;
    done.unwrap();
    assert_eq!(active(&world), "0");
}

/// Completes while the token waits, and changes the answer meanwhile.
async fn meanwhile<T>(world: &World, said: Option<StopState>, work: impl Future<Output = T>) -> T {
    let held = std::sync::Arc::new(Held::default());
    *world.answers.held.lock().unwrap() = Some(held.clone());
    let (done, ()) = tokio::join!(work, async {
        held.asked.notified().await;
        says(world, said);
        *world.answers.held.lock().unwrap() = None;
        held.go.notify_one();
    });
    done
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_between_the_proof_and_the_token_gives_no_token() {
    let world = World::new().await;
    let phone = trusted(&world);
    let first = sign_in(&world, &phone).await;
    let next = meanwhile(&world, STOPPED, renew(&world, first, &phone.phone_key)).await;
    assert!(next.is_err());
    says(&world, Some(CLEAR));
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    let work = complete(&world, session, evidence);
    let refused = text(Box::pin(meanwhile(&world, STOPPED, work)).await);
    assert!(refused.contains("WLT-0018"), "{refused}");
    assert_eq!(active(&world), "0");
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_level_that_falls_during_a_sign_in_trusts_no_new_phone() {
    for level in [
        ServiceLevel::Safe,
        ServiceLevel::ReadOnly,
        ServiceLevel::Closed,
    ] {
        let world = World::new().await;
        trusted(&world);
        let joining = joining(&world).await;
        let world = with_pin(world, &joining);
        let work = finish(&world, &joining, None);
        let refused = text(Box::pin(meanwhile(&world, Some(at(level)), work)).await);
        assert!(refused.contains("WLT-0017"), "{level:?} {refused}");
        assert_eq!(count(&world, "device"), "1");
        // A new one does not even begin, and the trusted phone still signs in.
        let (session, _) = start_by_number(&world, NUMBER).await;
        let keys = Phone {
            phone_key: PhoneKey::new(),
            approval_key: PhoneKey::new(),
        };
        let refused = text(register(&world, session, &keys).await);
        assert!(refused.contains("WLT-0017"), "{refused}");
    }
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn at_safe_the_trusted_phone_works_but_no_pin_or_limit_changes() {
    let world = World::new().await;
    let phone = trusted(&world);
    says(&world, Some(at(ServiceLevel::Safe)));
    let session = sign_in(&world, &phone).await;
    renew(&world, session, &phone.phone_key).await.unwrap();
    let present = crate::roles::sealed(&phone.phone_key, "present");
    let changed = crate::roles::change_pin(&world, &phone, session, present).await;
    assert!(text(changed).contains("WLT-0017"));
    let raised = crate::approvals::prepare(&world, &phone, session, "pricing.SetOwnLimit").await;
    assert!(text(raised).contains("WLT-0017"));
    assert_eq!(count(&world, "approval"), "0");
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_person_gets_no_approval_checked() {
    let (world, phone, session) = crate::approvals::ready().await;
    let submit = "movement.Submit";
    let prepared = crate::approvals::prepare(&world, &phone, session, submit).await;
    let content = crate::approvals::content_of(&prepared.unwrap());
    let proof = crate::approvals::signed(&phone.approval_key, &content);
    let request = crate::approvals::request(submit, &content, vec![proof], 1);
    for said in [STOPPED, None] {
        says(&world, said);
        let answer = crate::approvals::verify(&world, request.clone()).await;
        answer.unwrap_err();
        assert_eq!(count(&world, "evidence"), "0");
    }
    says(&world, Some(CLEAR));
    crate::approvals::verify(&world, request.clone())
        .await
        .unwrap();
    // The stored answer of a repeat is not given either.
    says(&world, STOPPED);
    let again = crate::approvals::verify(&world, request).await;
    assert!(text(again).contains("WLT-0018"));
}

// Verifies: IDN-124.
#[tokio::test]
async fn an_order_that_arrives_ends_the_sessions_without_a_request() {
    let world = World::new().await;
    let phone = trusted(&world);
    sign_in(&world, &phone).await;
    sign_in(&world, &phone).await;
    let party = PartyId::parse(PARTY).unwrap();
    let mut context = world.context();
    let done = world
        .sign_in
        .stop_arrived(&mut context, (party, None))
        .await;
    done.unwrap();
    assert_eq!(
        count(&world, "session WHERE end_reason = 'stop_order'"),
        "2"
    );
    assert_eq!(count(&world, "signal WHERE kind = 'session_ended'"), "2");
}

// Verifies: IDN-124, IDN-101.
#[tokio::test(flavor = "multi_thread")]
async fn a_recovery_stands_still_while_the_level_forbids_it() {
    let Recovering { world, .. } = recovering(identity::Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    confirmed(&world, id);
    says(&world, Some(at(ServiceLevel::Safe)));
    add_proof(&world, session, face()).await.unwrap();
    assert_eq!(look(&world, id).await.state, State::Proving);
    let started = by_person(&world, identity::IdentityRecoveryCase::LostPhone, session).await;
    assert!(text(started).contains("WLT-0017"));
    says(&world, None);
    add_proof(&world, session, face()).await.unwrap_err();
    assert_eq!(look(&world, id).await.state, State::Proving);
}

async fn change_number(world: &World, phone: &Phone, session: kit_ids::SessionId) -> String {
    let code = "314159";
    crate::roles::code_for_new_number(world, session, code);
    let done = crate::roles::renumber(world, phone, session, (code, true, 1)).await;
    format!("{:?}", done.unwrap_err())
}

const OWN: Option<StopState> = Some(StopState {
    stopped: Stopped::Own,
    level: ServiceLevel::Normal,
});

// Verifies: IDN-124, TRS-012.
#[tokio::test(flavor = "multi_thread")]
async fn under_an_own_stop_sign_in_goes_on_and_nothing_is_changed_or_paid() {
    let (world, phone, session) = crate::approvals::ready().await;
    says(&world, OWN);
    // Sign-in and renewal work, and no session is ended here.
    let second = sign_in(&world, &phone).await;
    renew(&world, second, &phone.phone_key).await.unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let mut context = world.context();
    let arrived = world
        .sign_in
        .stop_arrived(&mut context, (party, None))
        .await;
    arrived.unwrap();
    // The number, the PIN, a raised limit and a payment are refused.
    let changed = change_number(&world, &phone, session).await;
    assert!(changed.contains("WLT-0018"), "{changed}");
    let present = crate::roles::sealed(&phone.phone_key, "present");
    let pin = crate::roles::change_pin(&world, &phone, session, present).await;
    assert!(text(pin).contains("WLT-0018"));
    let raised = crate::approvals::prepare(&world, &phone, session, "pricing.SetOwnLimit").await;
    assert!(text(raised).contains("WLT-0018"));
    let submit = "movement.Submit";
    let prepared = crate::approvals::prepare(&world, &phone, session, submit).await;
    let shown = crate::approvals::content_of(&prepared.unwrap());
    let proof = crate::approvals::signed(&phone.approval_key, &shown);
    let request = crate::approvals::request(submit, &shown, vec![proof], 1);
    let answer = crate::approvals::verify(&world, request).await;
    assert!(text(answer).contains("WLT-0018"));
    assert_eq!(count(&world, "evidence"), "0");
    assert_eq!(
        count(&world, "session WHERE end_reason = 'stop_order'"),
        "0"
    );
    renew(&world, session, &phone.phone_key).await.unwrap();
}

// Verifies: IDN-124.
// Example: IDN-124/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_that_is_not_only_an_own_one_refuses_and_ends_the_sessions() {
    // What the program says of `fraud`, and of `own_stop` beside another order: `Full`
    // (the tests of the receiver and of the stop orders of a program).
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    says(&world, OWN);
    renew(&world, session, &phone.phone_key).await.unwrap();
    says(&world, STOPPED);
    let refused = renew(&world, session, &phone.phone_key).await;
    let refused = format!("{:?}", refused.unwrap_err());
    assert!(refused.contains("WLT-0018"), "{refused}");
    assert_eq!(
        count(&world, "session WHERE end_reason = 'stop_order'"),
        "1"
    );
    let (next, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, next, until);
    assert!(text(complete(&world, next, evidence).await).contains("WLT-0018"));
}
