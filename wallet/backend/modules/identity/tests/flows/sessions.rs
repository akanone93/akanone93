// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A running session: renewal, lock, end and the list of what ended.

use std::sync::Arc;
use std::time::Duration;

use identity::{EndSessionRequest, RenewTokenRequest, RenewTokenResponse, SignOutRequest};
use identity::{
    IdentityEndedKind, IdentityError as E, IdentityOtherSessions, IdentitySessionChoice,
};
use identity::{IdentitySessionState, ListSessionsRequest, ListSessionsResponse, Settings, op};
use identity::{UnlockSessionRequest, WatchEndedRequest, WatchEndedResponse};
use kit_contract::{Admitted, Call, Caller, Declared, Halt, Hash, Principal, Session, UuidText};
use kit_ids::{Instant, PartyId, SessionId};
use proofs::PersonKey;

use crate::phone::{Phone, begin, complete, finger, trusted};
use crate::world::{CELL, Held, PARTY, PhoneKey, World, hex};

const STRANGER: &str = "pty_01jv000000e00800000000000b";

/// The thumbprint as the pass of a request names it.
pub(crate) fn thumb(key: &PhoneKey) -> Hash {
    let thumbprint = PersonKey::new(&key.public()).unwrap().thumbprint();
    Hash::parse(&hex(thumbprint.as_bytes())).unwrap()
}

pub(crate) fn later(from: Instant, seconds: u64) -> Instant {
    let millis = from.unix_millis() + i64::try_from(seconds).unwrap() * 1000;
    Instant::from_unix_millis(millis).unwrap()
}

/// A request with a token of this session and a pass of this key.
pub(crate) fn asked<O: Declared>(session: SessionId, party: &str, key: &PhoneKey) -> Admitted<O> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(party).unwrap();
    let token = Session::proven(session, party, thumb(key));
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Customer, token, None).unwrap();
    let until = later(kit_ids::Clock::now(&kit_ids::SystemClock), 30);
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    Admitted::check(&Call::new(principal, until).with_key(key)).unwrap()
}

pub(crate) async fn sign_in<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
    phone: &Phone,
) -> SessionId {
    let (session, until) = begin(world).await;
    let evidence = finger(&phone.approval_key, session, until);
    complete(world, session, evidence).await.unwrap();
    session
}

async fn signed_in() -> (World, Phone, SessionId) {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    (world, phone, session)
}

pub(crate) async fn renew(
    world: &World,
    session: SessionId,
    key: &PhoneKey,
) -> Result<RenewTokenResponse, Halt<E>> {
    let admitted = asked::<op::RenewToken>(session, PARTY, key);
    let mut context = world.context();
    let request = RenewTokenRequest {};
    world
        .sign_in
        .renew_token(&mut context, &admitted, request)
        .await
}

async fn unlock(
    world: &World,
    phone: &Phone,
    session: SessionId,
    confirmation: identity::IdentityConfirmation,
) -> Result<IdentitySessionState, Halt<E>> {
    let admitted = asked::<op::UnlockSession>(session, PARTY, &phone.phone_key);
    let request = UnlockSessionRequest { confirmation };
    let mut context = world.context();
    let answer = world
        .sign_in
        .unlock_session(&mut context, &admitted, request)
        .await;
    answer.map(|answer| answer.session.state)
}

async fn sign_out(world: &World, phone: &Phone, session: SessionId) -> Result<(), Halt<E>> {
    let admitted = asked::<op::SignOut>(session, PARTY, &phone.phone_key);
    let mut context = world.context();
    let request = SignOutRequest {};
    let answer = world
        .sign_in
        .sign_out(&mut context, &admitted, request)
        .await;
    answer.map(|_| ())
}

async fn end(
    world: &World,
    session: SessionId,
    (party, key): (&str, &PhoneKey),
    choice: IdentitySessionChoice,
) -> Result<u32, Halt<E>> {
    let admitted = asked::<op::EndSession>(session, party, key);
    let request = EndSessionRequest { choice };
    let mut context = world.context();
    let answer = world
        .sign_in
        .end_session(&mut context, &admitted, request)
        .await;
    answer.map(|answer| answer.ended)
}

async fn list(
    world: &World,
    phone: &Phone,
    session: SessionId,
    (size, token): (u32, Option<kit_contract::Token>),
) -> Result<ListSessionsResponse, Halt<E>> {
    let admitted = asked::<op::ListSessions>(session, PARTY, &phone.phone_key);
    let request = ListSessionsRequest {
        party_id: None,
        acting_for: None,
        state: None,
        page_size: Some(size),
        page_token: token,
    };
    let mut context = world.context();
    world
        .sign_in
        .list_sessions(&mut context, &admitted, request)
        .await
}

async fn watch(world: &World, after: Option<kit_contract::Token>) -> WatchEndedResponse {
    let admitted = crate::world::module::<op::WatchEnded>();
    let request = WatchEndedRequest {
        after,
        lists_from: None,
    };
    let mut context = world.context();
    world
        .sign_in
        .watch_ended(&mut context, &admitted, request)
        .await
        .unwrap()
}

fn refused<T: std::fmt::Debug>(answer: Result<T, Halt<E>>, error: &E) {
    match answer {
        Err(Halt::Module(found)) => assert_eq!(found, *error),
        other => panic!("{other:?}"),
    }
}

fn signed_out(reason: &str) -> E {
    E::SignedOut {
        reason: kit_contract::Code::parse(reason).unwrap(),
    }
}

fn stored(world: &World, column: &str, session: SessionId) -> String {
    let id = hex(&session.to_bytes());
    world.db.ask(&format!(
        "SELECT {column} FROM identity.session WHERE id = '{id}'"
    ))
}

/// Ten minutes without a token.
fn idle(world: &World) {
    world.write(
        "UPDATE identity.session SET last_token_at = now() - interval '10 minutes'
         WHERE state = 'active'",
    );
}

fn minutes_ahead(world: &World, minutes: u64) -> Instant {
    later(world.now(), minutes * 60)
}

// Verifies: IDN-040, IDN-057.
#[tokio::test]
async fn the_next_token_needs_the_key_of_the_phone() {
    let (world, phone, session) = signed_in().await;
    renew(&world, session, &phone.phone_key).await.unwrap();
    assert_eq!(stored(&world, "token_no", session), "2");
    // A token that was copied arrives with the pass of another key: the session ends.
    let thief = PhoneKey::new();
    let answer = renew(&world, session, &thief).await;
    refused(answer, &E::DeviceNotTrusted);
    assert_eq!(stored(&world, "end_reason", session), "risk");
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &signed_out("risk"));
}

// Verifies: IDN-055.
#[tokio::test]
async fn an_idle_session_is_locked_until_the_person_confirms() {
    let (world, phone, session) = signed_in().await;
    idle(&world);
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &E::SessionLocked);
    assert_eq!(stored(&world, "state", session), "locked");
    let answer = list(&world, &phone, session, (10, None)).await;
    refused(answer, &E::SessionLocked);

    let until = minutes_ahead(&world, 4);
    let stranger = finger(&PhoneKey::new(), session, until);
    let answer = unlock(&world, &phone, session, stranger).await;
    refused(answer, &E::ProofInvalid);
    // Too far ahead, over, or for another session.
    for until in [minutes_ahead(&world, 6), world.now()] {
        let late = finger(&phone.approval_key, session, until);
        let answer = unlock(&world, &phone, session, late).await;
        refused(answer, &E::ProofInvalid);
    }
    let other = SessionId::parse("ses_01jv000000e00800000000000d").unwrap();
    let elsewhere = finger(&phone.approval_key, other, until);
    let answer = unlock(&world, &phone, session, elsewhere).await;
    refused(answer, &E::ProofInvalid);

    let right = finger(&phone.approval_key, session, until);
    let state = unlock(&world, &phone, session, right.clone()).await;
    assert_eq!(state.unwrap(), IdentitySessionState::Active);
    renew(&world, session, &phone.phone_key).await.unwrap();

    // The same confirmation counts once, also when the clock of the program is set back.
    idle(&world);
    refused(
        renew(&world, session, &phone.phone_key).await,
        &E::SessionLocked,
    );
    let answer = unlock(&world, &phone, session, right.clone()).await;
    refused(answer, &E::ProofInvalid);
    let back = world.now().unix_millis() - 60_000;
    world.clock.set(Instant::from_unix_millis(back).unwrap());
    let answer = unlock(&world, &phone, session, right).await;
    refused(answer, &E::ProofInvalid);
    assert_eq!(stored(&world, "state", session), "locked");
}

#[tokio::test]
async fn the_confirmation_of_a_sign_in_unlocks_nothing() {
    let world = World::new().await.settle(Settings {
        sign_in_seconds: 4 * 60,
        ..Settings::default()
    });
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    complete(&world, session, evidence.clone()).await.unwrap();
    idle(&world);
    let answer = unlock(&world, &phone, session, evidence).await;
    refused(answer, &E::ProofInvalid);
}

#[tokio::test]
async fn two_unlocks_at_once_with_one_confirmation_count_once() {
    let (world, phone, session) = signed_in().await;
    idle(&world);
    let right = finger(&phone.approval_key, session, minutes_ahead(&world, 4));
    let (one, two) = tokio::join!(
        unlock(&world, &phone, session, right.clone()),
        unlock(&world, &phone, session, right)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
}

// Verifies: IDN-055.
#[tokio::test]
async fn no_session_lasts_longer_than_its_lifetime() {
    let world = World::new().await.settle(Settings {
        session_seconds: 1,
        ..Settings::default()
    });
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    // The time of the database decides, whatever the clock of the program says.
    world.clock.set(Instant::from_unix_millis(0).unwrap());
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &signed_out("expired"));
    assert_eq!(stored(&world, "end_reason", session), "expired");
}

// Verifies: IDN-054.
#[tokio::test]
async fn a_sign_out_ends_at_once_and_the_watchers_learn_it() {
    let (world, phone, session) = signed_in().await;
    let before = watch(&world, None).await;
    assert_eq!(before.ended.len(), 0);
    sign_out(&world, &phone, session).await.unwrap();
    sign_out(&world, &phone, session).await.unwrap();
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &signed_out("signed_out"));
    let after = watch(&world, Some(before.position)).await;
    let named: Vec<_> = after.ended.iter().map(|e| (e.kind, e.session_id)).collect();
    assert_eq!(named, [(IdentityEndedKind::Session, Some(session))]);
    assert_eq!(watch(&world, None).await.ended.len(), 1);
    // A transaction that is still open anywhere on the server keeps the position back. The end is
    // then named again; it is never left out.
    let again = watch(&world, Some(after.position)).await;
    assert!(again.ended.iter().all(|e| e.session_id == Some(session)));
}

#[tokio::test]
async fn a_session_that_ends_while_its_token_is_made_gives_none() {
    let (world, phone, session) = signed_in().await;
    let held = Arc::new(Held::default());
    *world.answers.held.lock().unwrap() = Some(held.clone());
    let (renewed, ()) = tokio::join!(renew(&world, session, &phone.phone_key), async {
        held.asked.notified().await;
        sign_out(&world, &phone, session).await.unwrap();
        held.go.notify_one();
    });
    refused(renewed, &signed_out("signed_out"));
}

// Verifies: IDN-056.
#[tokio::test]
async fn closed_access_renews_nothing() {
    let (world, phone, session) = signed_in().await;
    world.write(
        "UPDATE identity.access SET state = 'read_only', read_until = now() + interval '1 day'",
    );
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &E::AccessBlocked);
    // Reading stays.
    list(&world, &phone, session, (10, None)).await.unwrap();
    let (world, phone, session) = signed_in().await;
    world.write("UPDATE identity.access SET state = 'blocked', blocked_by = 'customer'");
    let answer = renew(&world, session, &phone.phone_key).await;
    refused(answer, &E::AccessBlocked);
}

#[tokio::test]
async fn a_person_sees_and_ends_the_own_sessions_only() {
    let (world, phone, first) = signed_in().await;
    let second = sign_in(&world, &phone).await;
    let third = sign_in(&world, &phone).await;

    let page = list(&world, &phone, third, (2, None)).await.unwrap();
    let ids: Vec<_> = page.sessions.iter().map(|s| (s.id, s.current)).collect();
    assert_eq!(ids.len(), 2);
    let rest = list(&world, &phone, third, (2, page.next_page_token));
    let rest = rest.await.unwrap();
    assert_eq!(rest.sessions.len(), 1);
    assert!(rest.next_page_token.is_none());
    let all = page.sessions.iter().chain(&rest.sessions);
    assert_eq!(all.filter(|s| s.current).count(), 1);

    // Another person, with the ID of a session that is not the own one.
    world.write("INSERT INTO identity.access (party_id) VALUES (gen_random_uuid())");
    let thief = PhoneKey::new();
    let choice = IdentitySessionChoice::SessionId(first);
    let answer = end(&world, third, (STRANGER, &thief), choice.clone()).await;
    refused(answer, &E::DeviceNotTrusted);
    assert_eq!(stored(&world, "state", first), "active");
    // A session that arrives for another person ends; it was never theirs to use.
    assert_eq!(stored(&world, "end_reason", third), "risk");

    let own = (PARTY, &phone.phone_key);
    let company = IdentitySessionChoice::Others(IdentityOtherSessions {
        party_id: Some(PartyId::parse(STRANGER).unwrap()),
        kept_session_id: None,
    });
    let second_own = sign_in(&world, &phone).await;
    assert!(end(&world, second_own, own, company).await.is_err());
    assert_eq!(end(&world, second_own, own, choice).await.unwrap(), 1);
    let others = IdentitySessionChoice::Others(IdentityOtherSessions {
        party_id: None,
        kept_session_id: None,
    });
    assert_eq!(end(&world, second_own, own, others).await.unwrap(), 1);
    for ended in [first, second] {
        assert_eq!(stored(&world, "state", ended), "ended");
    }
    assert_eq!(stored(&world, "state", second_own), "active");
    let answer = renew(&world, second, &phone.phone_key).await;
    refused(answer, &signed_out("signed_out"));
}

#[tokio::test]
async fn staff_end_the_sessions_of_a_person_and_business_none() {
    let (world, _phone, session) = signed_in().await;
    let choice = IdentitySessionChoice::Others(IdentityOtherSessions {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        kept_session_id: None,
    });
    let admitted = kit_contract::testing::admitted::<op::EndSession>(Caller::Staff).unwrap();
    let request = EndSessionRequest {
        choice: choice.clone(),
    };
    let mut context = world.context();
    let answer = world
        .sign_in
        .end_session(&mut context, &admitted, request)
        .await;
    assert_eq!(answer.unwrap().ended, 1);
    assert_eq!(stored(&world, "end_reason", session), "staff");
    // Sessions of companies are not built: whoever asks for them is refused.
    let admitted = kit_contract::testing::admitted::<op::EndSession>(Caller::System).unwrap();
    if admitted.principal().calling_module() == Some(kit_contract::Module::Business) {
        let request = EndSessionRequest { choice };
        let answer = world
            .sign_in
            .end_session(&mut context, &admitted, request)
            .await;
        assert!(answer.is_err());
    }
}
