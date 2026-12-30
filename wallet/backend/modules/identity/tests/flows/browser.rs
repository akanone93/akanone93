// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions of a browser: the phone shows them and answers, the browser learns the state.

use identity::{AnswerApprovalRequest, GetApprovalRequest, IdentityAnswer};
use identity::{IdentityApprovalState as State, IdentityConfirmation, IdentityLevel};
use identity::{IdentityPlanned, IdentityPlannedChange, IdentityQuestion};
use identity::{ListOpenApprovalsRequest, PrepareApprovalRequest, PrepareApprovalResponse};
use identity::{VerifyApprovalRequest, op};
use kit_contract::{Admitted, Call, Caller, Channel, Code, Declared, Module, Principal};
use kit_contract::{Session, UuidText};
use kit_ids::{ApprovalId, CellId, Clock, PartyId, SessionId, SystemClock};

use crate::approvals::{content_of, request, signed, verify};
use crate::passkeys::base64;
use crate::sessions::{later, thumb};
use crate::web::{Portal, by_passkey, enrolled, portal};
use crate::world::{CELL, ORIGIN, PARTY, PhoneKey, World, bytes_of, hex};

/// A call of this person's session over this channel.
fn over<O: Declared>(channel: Channel, session: SessionId, key: &PhoneKey) -> Admitted<O> {
    let cell = CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let token = Session::proven(session, party, thumb(key));
    let principal = Principal::person(cell, channel, Caller::Customer, token, None).unwrap();
    let until = later(SystemClock.now(), 30);
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    Admitted::check(&Call::new(principal, until).with_key(key)).unwrap()
}

/// A person with the app on the phone and a signed-in browser.
async fn two_screens() -> (Portal, SessionId, PhoneKey) {
    let portal = portal().await;
    let passkey = enrolled(&portal).await;
    let key = PhoneKey::new();
    let (session, answer) = by_passkey(&portal.world, &passkey, &key, (ORIGIN, 2)).await;
    answer.unwrap();
    (portal, session, key)
}

async fn prepare(
    world: &World,
    session: SessionId,
    key: &PhoneKey,
) -> Result<PrepareApprovalResponse, String> {
    let change = IdentityPlannedChange {
        operation: Code::parse("movement.Submit").unwrap(),
        request: base64(b"{}"),
    };
    let request = PrepareApprovalRequest {
        planned: IdentityPlanned::Change(change),
    };
    let admitted = over::<op::PrepareApproval>(Channel::Business, session, key);
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let done = sign_in.prepare_approval(&mut context, &admitted, request);
    done.await.map_err(|halt| format!("{halt:?}"))
}

async fn listed(
    world: &World,
    (channel, session, key): (Channel, SessionId, &PhoneKey),
) -> Result<Vec<IdentityQuestion>, String> {
    let admitted = over::<op::ListOpenApprovals>(channel, session, key);
    let request = ListOpenApprovalsRequest {
        page_size: None,
        page_token: None,
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let done = sign_in.list_open_approvals(&mut context, &admitted, request);
    let done = done.await.map_err(|halt| format!("{halt:?}"));
    done.map(|answer| answer.questions)
}

async fn on_phone(portal: &Portal) -> Vec<IdentityQuestion> {
    let of = (Channel::App, portal.app, &portal.phone.phone_key);
    listed(&portal.world, of).await.unwrap()
}

async fn answer(
    world: &World,
    (channel, session, key): (Channel, SessionId, &PhoneKey),
    (approval_id, answer): (ApprovalId, IdentityAnswer),
) -> Result<State, String> {
    let admitted = over::<op::AnswerApproval>(channel, session, key);
    let request = AnswerApprovalRequest {
        approval_id,
        answer,
        web_number: None,
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let done = sign_in.answer_approval(&mut context, &admitted, request);
    let done = done.await.map_err(|halt| format!("{halt:?}"));
    done.map(|answer| answer.state)
}

/// The app hands in the signature of its phone over this content.
async fn hand_in(world: &World, content: &[u8], confirmation: IdentityConfirmation) {
    let cell = CellId::parse(CELL).unwrap();
    let operation = "identity.AnswerApproval";
    let principal = Principal::module(cell, Module::Identity, operation).unwrap();
    let until = later(world.now(), 30);
    let key = UuidText::parse("0190a000-0000-7000-8000-0000000000fe").unwrap();
    let caller: Admitted<op::VerifyApproval> =
        Admitted::check(&Call::new(principal, until).with_key(key)).unwrap();
    let request = VerifyApprovalRequest {
        operation: Code::parse(operation).unwrap(),
        action_key: UuidText::parse("0190a000-0000-7000-8000-0000000000fd").unwrap(),
        party_id: PartyId::parse(PARTY).unwrap(),
        content: base64(content),
        level: IdentityLevel::Approve,
        confirmations: vec![confirmation],
        approval_id: None,
        movement_id: None,
    };
    let mut ctx = world.context();
    let sign_in = &world.sign_in;
    let done = sign_in.verify_approval(&mut ctx, &caller, request);
    done.await.unwrap();
}

async fn state(portal: &Portal, session: SessionId, key: &PhoneKey, id: ApprovalId) -> State {
    let admitted = over::<op::GetApproval>(Channel::Business, session, key);
    let request = GetApprovalRequest { approval_id: id };
    let mut context = portal.world.context();
    let sign_in = &portal.world.sign_in;
    let done = sign_in.get_approval(&mut context, &admitted, request).await;
    done.unwrap().state
}

// Verifies: IDN-079, IDN-094.
// Example: IDN-079/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_phone_shows_browser_and_place_and_the_browser_learns_the_state_only() {
    let (portal, session, key) = two_screens().await;
    let prepared = prepare(&portal.world, session, &key).await.unwrap();
    let id = prepared.approval_id;
    let question = on_phone(&portal).await.remove(0);
    assert_eq!(question.approval_id, id);
    assert_eq!(question.content, prepared.content);
    assert_eq!(question.state, State::Open);
    let origin = question.origin;
    assert!(origin.browser.is_some() && origin.place.is_some());
    assert_eq!(state(&portal, session, &key, id).await, State::Open);
    // The browser neither reads the questions nor answers one, its own or another.
    let browser = (Channel::Business, session, &key);
    let refused = listed(&portal.world, browser).await.unwrap_err();
    assert!(refused.contains("WLT-0012"), "{refused}");
    let every_answer = [
        IdentityAnswer::Allow,
        IdentityAnswer::Deny,
        IdentityAnswer::NotMe,
    ];
    for no in every_answer {
        let refused = answer(&portal.world, browser, (id, no)).await;
        assert!(refused.unwrap_err().contains("WLT-0012"));
    }
    assert_eq!(state(&portal, session, &key, id).await, State::Open);
}

// Verifies: IDN-079.
#[tokio::test(flavor = "multi_thread")]
async fn two_questions_with_the_same_text_need_two_confirmations() {
    let (portal, session, key) = two_screens().await;
    let first = prepare(&portal.world, session, &key).await.unwrap();
    let second = prepare(&portal.world, session, &key).await.unwrap();
    assert_ne!(first.content, second.content);
    let content = content_of(&first);
    let yes = signed(&portal.phone.approval_key, &content);
    hand_in(&portal.world, &content, yes).await;
    let phone = (Channel::App, portal.app, &portal.phone.phone_key);
    let allow = |id| (id, IdentityAnswer::Allow);
    let done = answer(&portal.world, phone, allow(first.approval_id)).await;
    assert_eq!(done.unwrap(), State::Granted);
    // The same yes again, and the other question without its own signature.
    for id in [first.approval_id, second.approval_id] {
        let refused = answer(&portal.world, phone, allow(id)).await.unwrap_err();
        assert!(refused.contains("WLT-0012"), "{refused}");
    }
    let other = state(&portal, session, &key, second.approval_id).await;
    assert_eq!(other, State::Open);
}

// Verifies: IDN-094.
// Example: IDN-094/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_that_ends_or_is_late_is_shown_as_not_finished() {
    let (portal, session, key) = two_screens().await;
    let prepared = prepare(&portal.world, session, &key).await.unwrap();
    let id = hex(&prepared.approval_id.to_bytes());
    let web = hex(&session.to_bytes());
    portal.world.write(&format!(
        "UPDATE identity.session SET state = 'ended', end_reason = 'signed_out',
             ended_at = now() WHERE id = '{web}'"
    ));
    let question = on_phone(&portal).await.remove(0);
    assert_eq!(question.state, State::Cancelled);
    // A cancelled question takes no yes.
    let phone = (Channel::App, portal.app, &portal.phone.phone_key);
    let allow = (prepared.approval_id, IdentityAnswer::Allow);
    assert!(answer(&portal.world, phone, allow).await.is_err());
    // One whose time is over is expired, and takes none either.
    let late = "01900000-0000-7000-8000-00000000001e";
    portal.world.write(&format!(
        "INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
             content, content_hash, created_at, expires_at)
         SELECT '{late}', 'late', 'request', subject, party_id, level, content, content_hash,
             now() - interval '3 minutes', now() - interval '1 minute'
         FROM identity.approval WHERE id = '{id}';
         INSERT INTO identity.approval_state (approval_id, state) VALUES ('{late}', 'open');
         INSERT INTO identity.question (approval_id, channel, browser, place)
         VALUES ('{late}', 'browser', 'A browser', 'A town')"
    ));
    let questions = on_phone(&portal).await;
    assert!(questions.iter().any(|q| q.state == State::Expired));
    let late = ApprovalId::from_bytes(bytes_of(late)).unwrap();
    let refused = answer(&portal.world, phone, (late, IdentityAnswer::Allow)).await;
    assert!(refused.unwrap_err().contains("WLT-1392"));
}

// Verifies: IDN-079.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_asked_about_a_browser_that_cannot_be_named() {
    let (portal, session, key) = two_screens().await;
    *portal.world.answers.no_browser.lock().unwrap() = true;
    assert!(prepare(&portal.world, session, &key).await.is_err());
    let count = "SELECT count(*) FROM identity.question WHERE channel = 'browser'";
    assert_eq!(portal.world.db.ask(count), "0");
}

// Verifies: IDN-093.
#[tokio::test(flavor = "multi_thread")]
async fn neither_the_session_nor_the_key_of_a_browser_releases_anything() {
    let (portal, session, key) = two_screens().await;
    let prepared = prepare(&portal.world, session, &key).await.unwrap();
    let content = content_of(&prepared);
    let mut alone = request("movement.Submit", &content, Vec::new(), 1);
    alone.approval_id = Some(prepared.approval_id);
    assert!(verify(&portal.world, alone).await.is_err());
    let by_browser = vec![signed(&key, &content)];
    let by_browser = request("movement.Submit", &content, by_browser, 2);
    assert!(verify(&portal.world, by_browser).await.is_err());
    let used = "SELECT count(*) FROM identity.approval_state WHERE state = 'used'";
    assert_eq!(portal.world.db.ask(used), "0");
}
