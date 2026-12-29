// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payer codes: used once, only as confirmed, and never guessed.

use identity::{CancelPayerCodeRequest, CreatePayerCodeRequest, CreatePayerCodeResponse};
use identity::{IdentityError as E, IdentityPayerCodeInput, IdentityPayerCodePurpose as Purpose};
use identity::{IdentityPinState, IdentityTypedCode, RedeemPayerCodeRequest};
use identity::{RedeemPayerCodeResponse, Settings, op};
use kit_contract::{Admitted, Approved, Assurance, Call, Caller, Code, Device, EntityRef, Halt};
use kit_contract::{Hash, Module, PersonalText, Principal, Session, Strength, Token, UuidText};
use kit_ids::{ApprovalId, CellId, DeviceId, Instant, PartyId, SessionId};
use kit_money::{Currency, Money};
use proofs::PersonKey;

use crate::newphone::{count, module_error};
use crate::phone::{Phone, trusted};
use crate::roles::try_write;
use crate::sessions::sign_in;
use crate::world::{CELL, DEVICE, PARTY, World, hex};

const OUTLET: &str = "agt_01m8qedc00e008000000000001";
const OTHER: &str = "agt_01m8qedc00e008000000000002";
const NUMBER: &str = "+99955500101";

/// A person with a trusted phone and an open session, and evidence for every approval.
pub(crate) async fn ready() -> (World, Phone, SessionId) {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    PARTY.clone_into(&mut world.answers.person.lock().unwrap());
    *world.answers.evidence.lock().unwrap() = Some(b"the approval".to_vec());
    (world, phone, session)
}

fn later(world: &World) -> Instant {
    Instant::from_unix_millis(world.now().unix_millis() + 30_000).unwrap()
}

fn key(n: u8) -> UuidText {
    UuidText::parse(&format!("01890000-0000-7000-8000-0000000000{n:02}")).unwrap()
}

fn approval(n: u8) -> ApprovalId {
    ApprovalId::parse(&format!("apr_01jv000000e0080000000000{n:02}")).unwrap()
}

/// The request of the person with a confirmation of the content of a payer code.
fn confirmed(
    world: &World,
    phone: &Phone,
    session: SessionId,
    n: u8,
) -> Admitted<op::CreatePayerCode> {
    let cell = CellId::parse(CELL).unwrap();
    let thumb = PersonKey::new(&phone.phone_key.public())
        .unwrap()
        .thumbprint();
    let thumb = Hash::parse(&hex(thumb.as_bytes())).unwrap();
    let token = Session::proven(session, PartyId::parse(PARTY).unwrap(), thumb);
    let act = Code::parse("payer_code").unwrap();
    let content = Hash::parse(&"a".repeat(64)).unwrap();
    let approved = Approved::proven(approval(n), Strength::Approve, act, content);
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Customer, token, Some(approved));
    let device = Device {
        id: DeviceId::parse(DEVICE).unwrap(),
        assurance: Assurance::Al2,
    };
    let principal = principal.unwrap().on_device(device);
    Admitted::check(&Call::new(principal, later(world)).with_key(key(n))).unwrap()
}

fn money(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

pub(crate) fn terms(
    purpose: Purpose,
    ceiling: Option<i64>,
    only: Option<&str>,
) -> CreatePayerCodeRequest {
    CreatePayerCodeRequest {
        purpose,
        ceiling: ceiling.map(money),
        receiver_id: only.map(|id| EntityRef::parse(id).unwrap()),
    }
}

pub(crate) async fn make(
    world: &World,
    phone: &Phone,
    session: SessionId,
    (n, request): (u8, CreatePayerCodeRequest),
) -> Result<CreatePayerCodeResponse, Halt<E>> {
    let admitted = confirmed(world, phone, session, n);
    let mut context = world.context();
    let sign_in = &world.sign_in;
    sign_in
        .create_payer_code(&mut context, &admitted, request)
        .await
}

pub(crate) async fn cash(
    world: &World,
    phone: &Phone,
    session: SessionId,
    n: u8,
) -> CreatePayerCodeResponse {
    let request = terms(Purpose::CashOut, Some(1000), None);
    make(world, phone, session, (n, request)).await.unwrap()
}

pub(crate) fn typed(digits: &str) -> IdentityPayerCodeInput {
    IdentityPayerCodeInput::Typed(IdentityTypedCode {
        phone: PersonalText::new(NUMBER.to_owned()),
        digits: Token::parse(digits).unwrap(),
    })
}

fn other_digits(digits: &str) -> &'static str {
    if digits == "000000" {
        "111111"
    } else {
        "000000"
    }
}

pub(crate) fn request(
    input: IdentityPayerCodeInput,
    total: i64,
    at: &str,
    n: u8,
) -> RedeemPayerCodeRequest {
    RedeemPayerCodeRequest {
        input,
        purpose: Purpose::CashOut,
        operation: Code::parse("movement.Submit").unwrap(),
        action_key: key(n),
        receiver_id: EntityRef::parse(at).unwrap(),
        receiver_device_id: DeviceId::parse("dev_01m8qedc00e008000000000007").unwrap(),
        total: Some(money(total)),
        movement_id: None,
    }
}

async fn redeem_as(
    world: &World,
    (module, operation): (Module, &str),
    request: RedeemPayerCodeRequest,
) -> Result<RedeemPayerCodeResponse, Halt<E>> {
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::module(cell, module, operation).unwrap();
    let sent = Call::new(principal, later(world)).with_key(key(99));
    let admitted = Admitted::<op::RedeemPayerCode>::check(&sent).unwrap();
    let mut context = world.context();
    world
        .sign_in
        .redeem_payer_code(&mut context, &admitted, request)
        .await
}

pub(crate) async fn redeem(
    world: &World,
    request: RedeemPayerCodeRequest,
) -> Result<RedeemPayerCodeResponse, Halt<E>> {
    redeem_as(world, (Module::Movement, "movement.Submit"), request).await
}

fn shown<T: core::fmt::Debug>(answer: Result<T, Halt<E>>) -> String {
    let text = format!("{:?}", answer.unwrap_err());
    let at = text.find("WLT-").unwrap_or(0);
    text.chars().skip(at).take(8).collect()
}

fn state(world: &World, state: &str) -> String {
    count(world, &format!("payer_code WHERE state = '{state}'"))
}

// Verifies: IDN-080.
#[tokio::test]
async fn a_code_is_bound_to_its_terms_shown_again_on_a_repeat_and_ended_by_the_next() {
    let (world, phone, session) = ready().await;
    for refused in [
        terms(Purpose::CashOut, None, None),
        terms(Purpose::CashOut, Some(0), None),
        terms(Purpose::BalancePrint, Some(5), None),
        terms(
            Purpose::CashOut,
            Some(5),
            Some("pty_01jv000000e00800000000000a"),
        ),
    ] {
        let answer = make(&world, &phone, session, (1, refused)).await;
        assert_eq!(shown(answer), "WLT-0002");
    }
    assert_eq!(count(&world, "payer_code"), "0");

    let first = cash(&world, &phone, session, 1).await;
    assert_eq!(first.digits.as_str().len(), 6);
    assert_eq!(first.scan.as_str().len(), 32);
    assert_eq!(cash(&world, &phone, session, 1).await.digits, first.digits);
    assert_eq!(cash(&world, &phone, session, 1).await.scan, first.scan);
    let changed = terms(Purpose::CashOut, Some(2000), None);
    let reused = make(&world, &phone, session, (1, changed)).await;
    assert_eq!(shown(reused), "WLT-0007");
    let held = format!(
        "SELECT count(*) FROM identity.payer_code WHERE position('{}' IN row_to_json(payer_code)::text) > 0",
        first.scan.as_str()
    );
    assert_eq!(world.db.ask(&held), "0");

    let second = cash(&world, &phone, session, 2).await;
    assert_ne!(second.scan, first.scan);
    assert_eq!(
        (state(&world, "active"), state(&world, "ended")),
        ("1".into(), "1".into())
    );
    let old = IdentityPayerCodeInput::Scanned(first.scan);
    let answer = redeem(&world, request(old, 500, OUTLET, 1)).await;
    assert_eq!(module_error(answer), E::PayerCodeInvalid);
}

// Verifies: IDN-081.
// Example: IDN-081/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_outlets_at_once_get_one_approval_and_a_repeat_gets_the_same() {
    let (world, phone, session) = ready().await;
    let code = cash(&world, &phone, session, 1).await;
    let digits = code.digits.as_str();
    let (first, second) = tokio::join!(
        redeem(&world, request(typed(digits), 900, OUTLET, 1)),
        redeem(&world, request(typed(digits), 900, OTHER, 2)),
    );
    let (winner, loser, at, n) = match (first, second) {
        (Ok(winner), Err(loser)) => (winner, loser, OUTLET, 1),
        (Err(loser), Ok(winner)) => (winner, loser, OTHER, 2),
        other => panic!("not exactly one: {other:?}"),
    };
    assert_eq!(module_error::<()>(Err(loser)), E::PayerCodeInvalid);
    assert_eq!(winner.approval_id, approval(1));
    assert_eq!(winner.party_id, PartyId::parse(PARTY).unwrap());
    assert_eq!(state(&world, "redeemed"), "1");
    let again = redeem(&world, request(typed(digits), 900, at, n))
        .await
        .unwrap();
    assert_eq!(again.approval_id, winner.approval_id);
    let changed = redeem(&world, request(typed(digits), 800, at, n)).await;
    assert_eq!(module_error(changed), E::PayerCodeInvalid);
    let second_action = redeem(&world, request(typed(digits), 900, at, n + 10)).await;
    assert_eq!(module_error(second_action), E::PayerCodeInvalid);
}

// Verifies: IDN-082, IDN-083.
#[tokio::test]
async fn a_wrong_use_is_counted_and_the_last_try_ends_the_code() {
    let (world, phone, session) = ready().await;
    let code = {
        let only = terms(Purpose::CashOut, Some(1000), Some(OUTLET));
        make(&world, &phone, session, (1, only)).await.unwrap()
    };
    let digits = code.digits.as_str();
    let above = redeem(&world, request(typed(digits), 1001, OUTLET, 1)).await;
    assert_eq!(module_error(above), E::PayerCodeMismatch);
    let elsewhere = redeem(&world, request(typed(digits), 900, OTHER, 1)).await;
    assert_eq!(module_error(elsewhere), E::PayerCodeMismatch);
    let wrong = redeem(&world, request(typed(other_digits(digits)), 900, OUTLET, 1)).await;
    assert_eq!(module_error(wrong), E::PayerCodeInvalid);
    // Three refusals: the right digits come too late.
    let late = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(late), E::PayerCodeInvalid);
    assert_eq!(state(&world, "ended"), "1");
    assert_eq!(
        count(&world, "signal WHERE kind = 'payer_code_refused'"),
        "3"
    );
    let kinds =
        "SELECT string_agg(kind || '=' || count, ',' ORDER BY kind, count) FROM identity.attempt
                 WHERE kind LIKE 'receiver%' OR kind = 'payer_number'";
    assert_eq!(
        world.db.ask(kinds),
        "payer_number=4,receiver=1,receiver=3,receiver_phone=4"
    );
}

// Verifies: IDN-081, IDN-083.
#[tokio::test]
async fn only_the_right_caller_an_unexpired_code_and_a_usable_pin_redeem() {
    let (mut world, phone, session) = ready().await;
    let code = cash(&world, &phone, session, 1).await;
    let digits = code.digits.as_str();
    let by_agents = redeem_as(
        &world,
        (Module::Agents, "agent.PrintBalance"),
        request(typed(digits), 900, OUTLET, 1),
    )
    .await;
    assert_eq!(shown(by_agents), "WLT-0005");
    let mut foreign = request(typed(digits), 900, OUTLET, 1);
    foreign.operation = Code::parse("wallets.Close").unwrap();
    assert_eq!(shown(redeem(&world, foreign).await), "WLT-0005");
    let mut none = request(typed(digits), 900, OUTLET, 1);
    none.total = None;
    assert_eq!(shown(redeem(&world, none).await), "WLT-0002");

    // No answer of the PIN service and no evidence use nothing up.
    *world.answers.pin_silent.lock().unwrap() = true;
    let silent = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(shown(silent), "WLT-0010");
    *world.answers.pin_silent.lock().unwrap() = false;
    *world.answers.evidence.lock().unwrap() = None;
    let unproven = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert!(unproven.is_err());
    assert_eq!(state(&world, "active"), "1");
    *world.answers.evidence.lock().unwrap() = Some(b"the approval".to_vec());

    *world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::Locked);
    let locked = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(locked), E::PayerCodeInvalid);
    assert_eq!(state(&world, "ended"), "1");
    let refused = make(
        &world,
        &phone,
        session,
        (2, terms(Purpose::CashOut, Some(5), None)),
    )
    .await;
    assert_eq!(module_error(refused), E::PinLocked);
    *world.answers.pin_says.lock().unwrap() = None;

    world = world.settle(Settings {
        payer_code_seconds: 1,
        ..Settings::default()
    });
    let short = cash(&world, &phone, session, 3).await;
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let digits = short.digits.as_str();
    let late = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(late), E::PayerCodeInvalid);
    assert_eq!(state(&world, "expired"), "1");
}

// Verifies: IDN-056, IDN-080.
#[tokio::test]
async fn a_block_a_cancel_and_the_database_end_a_code() {
    let (world, phone, session) = ready().await;
    let code = cash(&world, &phone, session, 1).await;
    let cancel = async |n: u8| {
        let admitted =
            crate::sessions::asked::<op::CancelPayerCode>(session, PARTY, &phone.phone_key);
        let request = CancelPayerCodeRequest {
            approval_id: approval(n),
        };
        let mut context = world.context();
        let sign_in = &world.sign_in;
        sign_in
            .cancel_payer_code(&mut context, &admitted, request)
            .await
    };
    assert_eq!(shown(cancel(9).await), "WLT-0004");
    cancel(1).await.unwrap();
    cancel(1).await.unwrap();
    let digits = code.digits.as_str();
    let ended = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(ended), E::PayerCodeInvalid);

    let code = cash(&world, &phone, session, 2).await;
    crate::blocking::block(&world).await;
    assert_eq!(state(&world, "active"), "0");
    let digits = code.digits.as_str();
    let blocked = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(blocked), E::AccessBlocked);
    let guess = redeem(&world, request(typed(other_digits(digits)), 900, OUTLET, 1)).await;
    assert_eq!(module_error(guess), E::PayerCodeInvalid);
    crate::blocking::unblock(&world).await;

    // The role of the module itself cannot bring a code back, raise it or use it wrongly.
    let code_of = "WHERE state = 'ended'";
    for change in [
        format!("UPDATE identity.payer_code SET state = 'active' {code_of}"),
        format!("UPDATE identity.payer_code SET ceiling = ceiling + 1 {code_of}"),
    ] {
        assert!(try_write(&world, &change).contains("a code is fixed"));
    }
    *world.answers.evidence.lock().unwrap() = Some(b"the approval".to_vec());
    let session = sign_in(&world, &phone).await;
    cash(&world, &phone, session, 3).await;
    let used = "UPDATE identity.payer_code SET state = 'redeemed', redeemed_by =
        'agt_01m8qedc00e008000000000001', redeemed_for = gen_random_uuid(),
        redeemed_operation = 'movement.Submit'";
    let above = format!("{used}, redeemed_total = 1001 WHERE state = 'active'");
    assert!(try_write(&world, &above).contains("violates check constraint"));
    let tries =
        "UPDATE identity.payer_code SET wrong_tries = 0, max_tries = 3 WHERE state = 'active'";
    world.write(
        "UPDATE identity.payer_code SET wrong_tries = wrong_tries + 1 WHERE state = 'active'",
    );
    assert!(try_write(&world, tries).contains("a code is fixed"));
}

// Verifies: IDN-083.
#[tokio::test]
async fn tries_of_an_hour_are_limited_and_an_unknown_code_answers_like_a_wrong_one() {
    let (world, phone, session) = ready().await;
    let code = cash(&world, &phone, session, 1).await;
    let unknown = IdentityPayerCodeInput::Scanned(Token::parse(&"0".repeat(32)).unwrap());
    let answer = redeem(&world, request(unknown, 900, OUTLET, 1)).await;
    assert_eq!(module_error(answer), E::PayerCodeInvalid);
    let world = world.settle(Settings {
        phone_attempts: 2,
        ..Settings::default()
    });
    let digits = other_digits(code.digits.as_str());
    let second = redeem(&world, request(typed(digits), 900, OUTLET, 1)).await;
    assert_eq!(module_error(second), E::PayerCodeInvalid);
    let right = request(typed(code.digits.as_str()), 900, OUTLET, 1);
    assert_eq!(shown(redeem(&world, right).await), "WLT-0009");
}
