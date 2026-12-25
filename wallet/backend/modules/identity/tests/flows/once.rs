// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for one key, attacked: other content, callers, sessions and operations, the same
//! moment, a refusal, a stop, the end of the 7 days, the database and a blocked person.

use core::time::Duration;
use std::sync::Arc;

use identity::{BlockAccessRequest, BlockAccessResponse, CompleteSignInRequest, IdentityApi};
use identity::{IdentityCodePurpose, IdentityError as E, RenewTokenRequest, SendCodeRequest};
use identity::{SignOutRequest, UnblockAccessRequest, op};
use kit_contract::UuidText;
use kit_contract::testing::admitted;
use kit_contract::{Admitted, Call, Caller, Code, Declared, Halt, Halted, Principal, Session};
use kit_ids::{PartyId, SessionId};
use proofs::Word;

use crate::codes::by_number;
use crate::phone::{Phone, begin, finger, trusted};
use crate::sessions::sign_in;
use crate::stage::{behind, changes};
use crate::world::{CELL, DEVICE, Held, PARTY, PhoneKey, World, public};

const KEY: &str = "01890000-0000-7000-8000-00000000aaaa";
const STRANGER: &str = "pty_01jv000000e00800000000000b";

/// The code of an end; empty for an answer.
fn code<T>(outcome: Result<T, Halt<E>>) -> String {
    match outcome.map_err(Halted::from) {
        Ok(_) => String::new(),
        Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
        Err(Halted::Unknown(unresolved)) => unresolved.code().to_string(),
    }
}

/// The same principal asking under this key.
fn keyed<O: Declared>(principal: &Principal, key: &str) -> Admitted<O> {
    let until = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis() + 30_000;
    let until = kit_ids::Instant::from_unix_millis(until).unwrap();
    let call = Call::new(principal.clone(), until);
    Admitted::check(&call.with_key(UuidText::parse(key).unwrap())).unwrap()
}

fn staff<O: Declared>() -> Admitted<O> {
    keyed(admitted::<O>(Caller::Staff).unwrap().principal(), KEY)
}

fn customer<O: Declared>(session: SessionId, party: &str, key: &PhoneKey) -> Admitted<O> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(party).unwrap();
    let thumb = kit_contract::Hash::parse(&thumbprint_hex(key)).unwrap();
    let token = Session::proven(session, party, thumb);
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Customer, token, None).unwrap();
    keyed(&principal, KEY)
}

fn thumbprint_hex(key: &PhoneKey) -> String {
    let word = proofs::Hash::read(&key.thumbprint()).unwrap();
    crate::world::hex(word.as_bytes())
}

async fn block(world: &World, reason: &str) -> Result<BlockAccessResponse, Halt<E>> {
    let request = BlockAccessRequest {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        reason_code: Code::parse(reason).unwrap(),
        read_until: None,
    };
    let admitted = staff::<op::BlockAccess>();
    IdentityApi::block_access(&world.sign_in, &mut world.context(), &admitted, request).await
}

async fn unblock(world: &World) -> Result<(), Halt<E>> {
    let request = UnblockAccessRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        reason_code: Code::parse("checked").unwrap(),
        device_ids: Vec::new(),
    };
    let admitted = staff::<op::UnblockAccess>();
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::unblock_access(sign_in, &mut context, &admitted, request);
    done.await.map(|_| ())
}

async fn send(world: &World, session: SessionId) -> Result<kit_ids::Instant, Halt<E>> {
    let request = SendCodeRequest {
        purpose: IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    let admitted = keyed::<op::SendCode>(public::<op::SendCode>().principal(), KEY);
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::send_code(sign_in, &mut context, &admitted, request);
    done.await.map(|answer| answer.expires_at)
}

async fn sign_out(world: &World, asking: Admitted<op::SignOut>) -> Result<SessionId, Halt<E>> {
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::sign_out(sign_in, &mut context, &asking, SignOutRequest {});
    done.await.map(|answer| answer.session_id)
}

async fn renew(world: &World, session: SessionId, key: &PhoneKey) -> Result<(), Halt<E>> {
    let asking = customer::<op::RenewToken>(session, PARTY, key);
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::renew_token(sign_in, &mut context, &asking, RenewTokenRequest {});
    done.await.map(|_| ())
}

async fn finish(world: &World, request: &CompleteSignInRequest) -> Result<(), Halt<E>> {
    let public = public::<op::CompleteSignIn>();
    let asking = keyed::<op::CompleteSignIn>(public.principal(), KEY);
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::complete_sign_in(sign_in, &mut context, &asking, request.clone());
    done.await.map(|_| ())
}

async fn completion(world: &World, phone: &Phone) -> CompleteSignInRequest {
    let (session, until) = begin(world).await;
    CompleteSignInRequest {
        session_id: session,
        confirmation: Some(finger(&phone.approval_key, session, until)),
        passkey: None,
        replaced_device_id: None,
    }
}

fn keys_held(world: &World, what: &str) -> String {
    let query = format!("SELECT count(*) FROM identity.request WHERE {what}");
    world.db.ask(&query).trim().to_owned()
}

fn tokens(world: &World) -> u64 {
    let count = &world.answers.tokens;
    u64::try_from(count.load(std::sync::atomic::Ordering::SeqCst)).unwrap()
}

// Verifies: ARC-030.
#[tokio::test]
async fn a_repeat_gets_the_stored_answer_and_the_key_is_bound() {
    let world = World::new().await;
    trusted(&world);
    let first = block(&world, "stolen").await.unwrap();
    let effects = changes(&world);
    assert_eq!(block(&world, "stolen").await.unwrap(), first);
    assert_eq!(code(block(&world, "lost").await), "WLT-0007");
    assert_eq!(changes(&world), effects);

    // Another member of staff and another operation have keys of their own.
    let other = kit_contract::testing::Ask::by(
        <op::BlockAccess as Declared>::OPERATION,
        &<op::BlockAccess as Declared>::OPERATION.access[2],
    );
    let other = other.another().call().unwrap();
    let other = keyed::<op::BlockAccess>(other.principal(), KEY);
    let request = BlockAccessRequest {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        reason_code: Code::parse("lost").unwrap(),
        read_until: None,
    };
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = IdentityApi::block_access(sign_in, &mut context, &other, request);
    assert_eq!(code(done.await), "");
    assert_eq!(code(unblock(&world).await), "");
    assert_eq!(keys_held(&world, "true"), "3");

    // Nothing that is stored can be read.
    let readable = "position(convert_to('stolen', 'UTF8') IN answer) > 0
        OR position(convert_to('pty_', 'UTF8') IN answer) > 0
        OR position(convert_to('blocked', 'UTF8') IN answer) > 0";
    assert_eq!(keys_held(&world, readable), "0");
    assert_eq!(keys_held(&world, "answer IS NOT NULL"), "3");
}

// Verifies: ARC-030, IDN-056.
#[tokio::test]
async fn another_session_person_or_a_blocked_one_learns_nothing_by_an_old_key() {
    let world = World::new().await;
    let phone = trusted(&world);
    let first = sign_in(&world, &phone).await;
    let second = sign_in(&world, &phone).await;
    let key = &phone.phone_key;
    let own = || customer::<op::SignOut>(first, PARTY, key);
    assert_eq!(sign_out(&world, own()).await.unwrap(), first);
    assert_eq!(sign_out(&world, own()).await.unwrap(), first);
    let other = customer::<op::SignOut>(second, PARTY, key);
    assert_eq!(code(sign_out(&world, other).await), "WLT-0007");
    let stranger = customer::<op::SignOut>(first, STRANGER, key);
    assert_eq!(code(sign_out(&world, stranger).await), "WLT-1370");

    // Where the function decides, it decides again: no token after the block.
    assert_eq!(code(renew(&world, second, key).await), "");
    let given = tokens(&world);
    // The next token, which identity.md gives while the session is active; none is stored.
    assert_eq!(code(renew(&world, second, key).await), "");
    assert_eq!(tokens(&world), given + 1);
    let kept = "operation = 'identity.RenewToken' AND answer IS NULL AND turn = 2";
    assert_eq!(keys_held(&world, kept), "1");
    let given = tokens(&world);
    assert_eq!(code(block(&world, "stolen").await), "");
    let refused = code(renew(&world, second, key).await);
    assert!(
        ["WLT-1380", "WLT-1430"].contains(&refused.as_str()),
        "{refused}"
    );
    assert_eq!(tokens(&world), given);
}

// Verifies: ARC-030.
#[tokio::test]
async fn a_token_is_never_stored_and_its_request_is_carried_out_once() {
    let world = World::new().await;
    let phone = trusted(&world);
    let request = completion(&world, &phone).await;
    let held = Arc::new(Held::default());
    *world.answers.held.lock().unwrap() = Some(held.clone());
    // The repeat arrives while the first request runs, and waits for it.
    let (first, repeat) = tokio::join!(finish(&world, &request), async {
        held.asked.notified().await;
        let waiting = finish(&world, &request);
        tokio::pin!(waiting);
        let early = tokio::time::timeout(Duration::from_millis(300), &mut waiting).await;
        assert!(early.is_err(), "the repeat did not wait");
        held.go.notify_one();
        waiting.await
    });
    *world.answers.held.lock().unwrap() = None;
    assert_eq!(code(first), "");
    assert_eq!(code(repeat), "WLT-0008");
    assert_eq!(tokens(&world), 1);
    assert_eq!(code(finish(&world, &request).await), "WLT-0008");
    let mut other = request.clone();
    other.replaced_device_id = Some(kit_ids::DeviceId::parse(DEVICE).unwrap());
    assert_eq!(code(finish(&world, &other).await), "WLT-0007");
    assert_eq!(code(block(&world, "stolen").await), "");
    assert_eq!(code(finish(&world, &request).await), "WLT-0008");
    assert_eq!(tokens(&world), 1);
    let stored = "operation = 'identity.CompleteSignIn' AND answer IS NULL AND state = 'done'";
    assert_eq!(keys_held(&world, stored), "1");
}

// Verifies: ARC-030.
#[tokio::test]
async fn public_callers_and_two_at_the_same_moment() {
    let world = World::new().await;
    let session = by_number(&world).await;
    let (one, two) = tokio::join!(send(&world, session), send(&world, session));
    assert_eq!(one.unwrap(), two.unwrap());
    assert_eq!(world.answers.codes.lock().unwrap().len(), 1);
    // Another caller who is not known either, with a sign-in of their own.
    let theirs = by_number(&world).await;
    assert_eq!(code(send(&world, theirs).await), "WLT-0007");
    assert_eq!(world.answers.codes.lock().unwrap().len(), 1);

    let start = || async {
        let public = public::<op::StartSignIn>();
        let asking = keyed::<op::StartSignIn>(public.principal(), KEY);
        let device = kit_ids::DeviceId::parse(DEVICE).unwrap();
        let request = identity::StartSignInRequest {
            start: identity::IdentitySignInStart::DeviceId(device),
        };
        let sign_in = &world.sign_in;
        let cause = kit_db::Cause::operation("identity.StartSignIn");
        world
            .context()
            .transaction_boxed(cause, |tx| {
                let (asking, request) = (&asking, request.clone());
                Box::pin(async move {
                    let answer = IdentityApi::start_sign_in(sign_in, tx, asking, request).await;
                    answer.map_err(|refusal| Refused(Halted::from(refusal.pass())))
                })
            })
            .await
    };
    let before = crate::newphone::count(&world, "session");
    let (one, two) = tokio::join!(start(), start());
    let (won, lost) = if one.is_ok() { (one, two) } else { (two, one) };
    assert!(won.is_ok());
    let Err(Refused(Halted::Refused(refused))) = lost else {
        panic!("both began");
    };
    assert_eq!(refused.failure.code().to_string(), "WLT-0008");
    let after = crate::newphone::count(&world, "session");
    let number = |text: String| text.trim().parse::<u32>().unwrap();
    assert_eq!(number(after), number(before) + 1);
}

#[derive(Debug)]
struct Refused(Halted);

impl From<kit_db::DbError> for Refused {
    fn from(error: kit_db::DbError) -> Self {
        panic!("{error:?}")
    }
}

// Verifies: ARC-030.
#[tokio::test]
async fn a_refusal_frees_the_key_and_a_stop_holds_it_for_30_seconds() {
    let world = World::new().await;
    // Nobody is known yet, so the block cannot be lifted.
    assert_eq!(code(unblock(&world).await), "WLT-0002");
    assert_eq!(keys_held(&world, "state = 'free'"), "1");
    trusted(&world);
    assert_eq!(code(unblock(&world).await), "");
    assert_eq!(keys_held(&world, "state = 'done' AND turn = 2"), "1");

    // As a stop between the effect and the answer leaves it.
    let stopped = "UPDATE identity.request SET state = 'running', answer = NULL";
    behind(&world, "request", stopped);
    assert_eq!(code(unblock(&world).await), "WLT-0008");
    let late = "UPDATE identity.request SET claimed_at = now() - interval '31 seconds'";
    behind(&world, "request", late);
    // What gives access never runs late: a block may stand since.
    assert_eq!(code(unblock(&world).await), "WLT-0008");
    assert_eq!(keys_held(&world, "state = 'running' AND turn = 2"), "1");

    assert_eq!(code(block(&world, "stolen").await), "");
    behind(&world, "request", stopped);
    assert_eq!(code(block(&world, "stolen").await), "WLT-0008");
    behind(&world, "request", late);
    assert_eq!(code(block(&world, "stolen").await), "");
    assert_eq!(keys_held(&world, "state = 'done' AND turn = 2"), "1");
}

// Verifies: ARC-030.
#[tokio::test]
async fn a_key_is_forgotten_after_7_days_and_not_before() {
    let world = World::new().await;
    trusted(&world);
    assert_eq!(code(block(&world, "stolen").await), "");
    let mut context = world.context();
    let age = |days: &str| {
        let older = format!("UPDATE identity.request SET first_at = now() - interval '{days}'");
        behind(&world, "request", &older);
    };
    age("6 days 23 hours");
    assert_eq!(
        world.sign_in.forget_requests(&mut context).await.unwrap(),
        0
    );
    assert_eq!(code(block(&world, "lost").await), "WLT-0007");
    age("7 days 1 minute");
    assert_eq!(
        world.sign_in.forget_requests(&mut context).await.unwrap(),
        1
    );
    assert_eq!(code(block(&world, "lost").await), "");
}

// Verifies: ARC-030.
#[tokio::test]
async fn the_database_keeps_the_rules_of_a_key_against_the_module() {
    let world = World::new().await;
    trusted(&world);
    assert_eq!(code(block(&world, "stolen").await), "");
    let refused = |statement: &str, why: &str| {
        let said = world.attempt(statement).unwrap_err();
        assert!(said.contains(why), "{statement}: {said}");
    };
    let set = |change: &str| format!("UPDATE identity.request SET {change}");
    refused(&set("answer = '\\x00'"), "request has ended");
    refused(&set("state = 'free', answer = NULL"), "request has ended");
    refused(
        &set("state = 'running', turn = 2, answer = NULL"),
        "key is taken",
    );
    refused(&set("content = sha256('other')"), "key is bound");
    refused(&set("again = true"), "key is bound");
    refused(&set("first_at = now() - interval '8 days'"), "key is bound");
    refused("DELETE FROM identity.request", "key is still kept");

    let open = |operation: &str| {
        format!(
            "INSERT INTO identity.request (caller, operation, key, content, again, claimed_at,
                 first_at) VALUES (sha256('c'), '{operation}', gen_random_uuid(), sha256('d'),
                 false, now(), now())"
        )
    };
    let end = "UPDATE identity.request SET state = 'done', answer = '\\x01'
        WHERE caller = sha256('c')";
    refused(
        &format!("{}; {}", open("identity.EndSession"), set("turn = 3")),
        "request has ended",
    );
    refused(
        &open("identity.SendCode")
            .replace("false, now()", "false, now() - interval '1 day'")
            .replace(
                "INSERT INTO identity.request (",
                "INSERT INTO identity.request (turn, ",
            )
            .replace("VALUES (", "VALUES (2, "),
        "a key begins with its request",
    );
    for operation in [
        "StartSignIn",
        "AddProof",
        "CompleteSignIn",
        "GetChallenge",
        "SwitchRole",
        "RegisterDevice",
        "PrepareApproval",
        "ScanWebCode",
        "StartUssdSession",
        "VerifyUssdPin",
        "StartRecovery",
        "StopRecovery",
        "CompleteRecovery",
        "RenewToken",
        "CreatePayerCode",
        "RedeemPayerCode",
        "GetEvidence",
    ] {
        let statement = format!("{}; {end}", open(&format!("identity.{operation}")));
        refused(&statement, "23514");
    }
    world.write(&format!("{}; {end}", open("identity.EndSession")));
}
