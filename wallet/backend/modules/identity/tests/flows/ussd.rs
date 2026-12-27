// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sessions on USSD and the PIN for the private pages: what is refused.

use crate::approvals::{request, verify as verified};
use identity::IdentityConfirmation;
use identity::{CreatePayerCodeRequest, IdentityPayerCodePurpose};
use identity::{IdentitySealedPin, IdentityUssdStart, IdentityWay, Settings, SignOutRequest};
use identity::{StartUssdSessionRequest, StartUssdSessionResponse, VerifyUssdPinRequest, op};
use kit_contract::{Admitted, Approved, Assurance, Call, Caller, Code, Device, Hash};
use kit_contract::{PersonalText, Principal};
use kit_contract::{Session, Strength, UuidText};
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use pin_fake::PinFake;
use proofs::{Algorithm, Binding, Channel, Common, Draft, Entry, Env, Keys, PinChannel, PinProof};
use proofs::{PinPurpose, PinWay, Reference, SignedBytes, UssdInput, Word};

use crate::phone::{row_id, trusted};
use crate::pin::{pin_service, text};
use crate::sessions::thumb;
use crate::world::{CELL, DEVICE, PARTY, PhoneKey, World, cell, module, shown};

const NUMBER: &str = "+251911000001";
pub(crate) const LINE: &str = "operator-session-1";
const ENVELOPE: &[u8] = b"sealed-pin";

fn millis(at: u64) -> proofs::Instant {
    proofs::Instant::from_millis(at).unwrap()
}

pub(crate) fn common(issuer: &str, now: Instant, life: u64) -> Common {
    let now = u64::try_from(now.unix_millis()).unwrap();
    Common {
        iss: Word::read(issuer).unwrap(),
        aud: vec![Word::read("identity").unwrap()],
        cell: cell(),
        env: Env::Test,
        iat: millis(now),
        exp: millis(now + life),
        jti: Word::read("statement-1").unwrap(),
    }
}

/// The statement of a gateway with this key.
pub(crate) fn said(world: &World, key: &PhoneKey, body: &UssdInput) -> String {
    let kid = Word::read("gw-1").unwrap();
    let common = common("ussd", world.now(), 60_000);
    let draft = Draft::new(Algorithm::Es256, &kid, &common, body).unwrap();
    let signature = key.sign(draft.bytes());
    draft.sign(&signature).unwrap().as_str().to_owned()
}

pub(crate) fn gateway(world: &World) -> &PhoneKey {
    world.answers.gateway.get().unwrap()
}

pub(crate) fn dialled(line: &str, number: &str) -> UssdInput {
    let number = proofs::Phone::read(number).unwrap();
    UssdInput::start(Word::read(line).unwrap(), &number)
}

async fn start(
    world: &World,
    statement: &str,
    extra_input: bool,
) -> Result<StartUssdSessionResponse, String> {
    let request = StartUssdSessionRequest {
        statement: text(statement.as_bytes()),
        phone: PersonalText::new(NUMBER.to_owned()),
        extra_input,
    };
    let admitted = module::<op::StartUssdSession>();
    let mut ctx = world.context();
    let sign_in = &world.sign_in;
    let answer = sign_in
        .start_ussd_session(&mut ctx, &admitted, request)
        .await;
    answer.map_err(|halt| format!("{halt:?}"))
}

/// A person with access, and a session that the number has dialled.
pub(crate) async fn line(world: &World, operator: &str) -> SessionId {
    let statement = said(world, gateway(world), &dialled(operator, NUMBER));
    let answer = start(world, &statement, false).await.unwrap();
    assert_eq!(answer.start, IdentityUssdStart::Menu);
    answer.session_id.unwrap()
}

fn state(world: &World, what: &str) -> String {
    world.db.ask(&format!(
        "SELECT count(*) FROM identity.session WHERE channel = 'ussd' AND {what}"
    ))
}

// Verifies: IDN-110, IDN-112, PRF-022.
// Example: PRF-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_begins_only_with_what_the_gateway_has_seen_from_this_number() {
    let world = World::new().await;
    trusted(&world);
    let other_key = PhoneKey::new();
    let good = dialled(LINE, NUMBER);
    let secret = UssdInput::secret(Word::read(LINE).unwrap(), NUMBER.as_bytes());
    for statement in [
        said(&world, &other_key, &good),
        said(&world, gateway(&world), &dialled(LINE, "+251911000002")),
        said(&world, gateway(&world), &secret),
        "nothing".to_owned(),
    ] {
        let refused = start(&world, &statement, false).await.unwrap_err();
        assert!(refused.contains("PROOF_INVALID"), "{refused}");
    }
    let statement = said(&world, gateway(&world), &good);
    let refused = start(&world, &statement, true).await.unwrap_err();
    assert!(refused.contains("PIN_IN_DIAL_STRING"), "{refused}");
    *world.answers.ussd.lock().unwrap() = None;
    let silent = start(&world, &statement, false).await.unwrap_err();
    assert!(silent.contains("DEPENDENCY_UNAVAILABLE"), "{silent}");
    *world.answers.ussd.lock().unwrap() = Some(false);
    let refused = start(&world, &statement, false).await.unwrap_err();
    assert!(refused.contains("REFUSED_BY_CHECK"), "{refused}");
    *world.answers.ussd.lock().unwrap() = Some(true);
    "nobody".clone_into(&mut world.answers.person.lock().unwrap());
    let unknown = start(&world, &statement, false).await.unwrap();
    assert_eq!(unknown.start, IdentityUssdStart::Public);
    assert!(unknown.session_id.is_none() && unknown.token.is_none());
    assert_eq!(state(&world, "true"), "0");
    PARTY.clone_into(&mut world.answers.person.lock().unwrap());

    let first = line(&world, LINE).await;
    let claims = world.answers.claims.lock().unwrap().clone().unwrap();
    assert_eq!((claims.way, claims.key.as_str()), (IdentityWay::None, LINE));
    assert_eq!(claims.device, None);
    // The statement opens one session, also after its end.
    let repeat = said(&world, gateway(&world), &good);
    let refused = start(&world, &repeat, false).await.unwrap_err();
    assert!(refused.contains("PROOF_INVALID"), "{refused}");
    assert_eq!(state(&world, "state = 'active'"), "1");
    let second = line(&world, "operator-session-2").await;
    assert_ne!(first, second);
    assert_eq!(state(&world, "state = 'active'"), "1");
    assert_eq!(state(&world, "end_reason = 'replaced'"), "1");

    let by_hand = format!(
        "INSERT INTO identity.session (id, party_id, channel, path, state, key, way,
             signed_in_at, expires_at)
         VALUES (gen_random_uuid(), '{}', 'ussd', 'ussd', 'active', 'x', 'none', now(),
             now() + interval '2 minutes')",
        row_id(PARTY)
    );
    let answer = world.attempt(&by_hand).unwrap_err();
    assert!(answer.contains("23505"), "{answer}");
    let long = by_hand.replace("2 minutes", "1 hour");
    let answer = world.attempt(&long).unwrap_err();
    assert!(answer.contains("23514"), "{answer}");
    let pin = "UPDATE identity.session SET way = 'pin' WHERE state = 'active'";
    let answer = world.attempt(pin).unwrap_err();
    assert!(answer.contains("WC003: session is fixed"), "{answer}");

    sign_out(&world, second).await.unwrap();
    assert_eq!(state(&world, "state = 'active'"), "0");
}

async fn sign_out(world: &World, session: SessionId) -> Result<(), String> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let token = Session::proven(session, party, thumb(&PhoneKey::new()));
    let channel = kit_contract::Channel::Ussd;
    let principal = Principal::person(cell, channel, Caller::Customer, token, None).unwrap();
    let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let until = Instant::from_unix_millis(now + 30_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    let request = Call::new(principal, until).with_key(key);
    let admitted: Admitted<op::SignOut> = Admitted::check(&request).unwrap();
    let mut ctx = world.context();
    let done = world
        .sign_in
        .sign_out(&mut ctx, &admitted, SignOutRequest {});
    done.await.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-110.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_a_blocked_person_and_a_flood_get_no_session() {
    let world = World::new().await;
    trusted(&world);
    let statement = said(&world, gateway(&world), &dialled(LINE, NUMBER));
    let person = row_id(PARTY);
    world.write(&format!(
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'customer', reason = 'x'
         WHERE party_id = '{person}'"
    ));
    let refused = start(&world, &statement, false).await.unwrap_err();
    assert!(refused.contains("ACCESS_BLOCKED"), "{refused}");
    world.write("UPDATE identity.access SET state = 'open', blocked_by = NULL, reason = NULL");
    world.write(&format!(
        "INSERT INTO identity.guardian (party_id, guardian_id)
         VALUES ('{person}', gen_random_uuid())"
    ));
    let refused = start(&world, &statement, false).await.unwrap_err();
    assert!(refused.contains("GUARDIAN_NEEDED"), "{refused}");
    assert_eq!(state(&world, "true"), "0");

    let world = world.settle(Settings {
        number_attempts: 2,
        ..Settings::default()
    });
    let refused = start(&world, &statement, false).await.unwrap_err();
    assert!(refused.contains("TOO_MANY_REQUESTS"), "{refused}");
}

/// The page `view` of a session, and the statement over the envelope typed on a line.
fn page(world: &World, session: SessionId, operator: &str) -> IdentitySealedPin {
    page_for(world, session, operator, 60)
}

/// The same page, confirmed for this many seconds.
pub(crate) fn page_for(
    world: &World,
    session: SessionId,
    operator: &str,
    seconds: u64,
) -> IdentitySealedPin {
    let until = (u64::try_from(world.now().unix_millis()).unwrap() / 1000 + seconds) * 1000;
    let binding = Binding {
        reference: Reference::read(&session.to_string()).unwrap(),
        until: millis(until),
    };
    let content = proofs::content(&Entry::View, &binding, Channel::Ussd).unwrap();
    let content = content.write().unwrap();
    let body = UssdInput::secret(Word::read(operator).unwrap(), ENVELOPE);
    let statement = said(world, gateway(world), &body);
    IdentitySealedPin {
        envelope: text(ENVELOPE),
        content: text(content.as_bytes()),
        shown: text(shown().as_bytes()),
        signature: None,
        ussd_input: Some(text(statement.as_bytes())),
        to_name: None,
    }
}

/// A PIN service that answers exactly this request with a proof for this purpose and channel.
pub(crate) fn answering(
    world: World,
    sealed: &IdentitySealedPin,
    said: (PinPurpose, PinChannel),
) -> World {
    answering_for(world, sealed, "PIN_PURPOSE_VIEW", said)
}

/// The same, where the PIN service is asked for this purpose.
pub(crate) fn answering_for(
    world: World,
    sealed: &IdentitySealedPin,
    asked: &str,
    (purpose, channel): (PinPurpose, PinChannel),
) -> World {
    let (service, keys): (PhoneKey, Keys) = pin_service();
    let raw = |value: &kit_contract::Base64| crate::phone::bytes(value);
    let signed = SignedBytes::new(&cell(), &raw(&sealed.content), &raw(&sealed.shown));
    let body = PinProof {
        subject: Word::read(PARTY).unwrap(),
        purpose,
        signed_hash: signed.hash(),
        channel,
        device: Word::read(LINE).unwrap(),
        set_at: millis(1_000),
        set_by: PinWay::First,
    };
    let kid = Word::read("pin-1").unwrap();
    let common = common("pin", world.now(), 300_000);
    let draft = Draft::new(Algorithm::Es256, &kid, &common, &body).unwrap();
    let signature = service.sign(draft.bytes());
    let proof = draft.sign(&signature).unwrap();
    let script = format!(
        r#"[{{ "name": "right", "operation": "CheckPin", "caller": "system",
        "request": {{"partyId": "{PARTY}", "purpose": "{asked}",
        "maker": {{"ussdInput": "{}"}},
        "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}}}},
        "answer": {{"pinProof": "{}"}}, "varies": ["pinProof"] }}]"#,
        sealed.ussd_input.as_ref().unwrap().as_str(),
        sealed.envelope.as_str(),
        sealed.content.as_str(),
        sealed.shown.as_str(),
        text(proof.as_str().as_bytes()).as_str(),
    );
    world.again(PinFake::new(&script).unwrap(), keys)
}

async fn verify(
    world: &World,
    session: SessionId,
    sealed_pin: IdentitySealedPin,
) -> Result<(), String> {
    let admitted = module::<op::VerifyUssdPin>();
    let request = VerifyUssdPinRequest {
        session_id: session,
        sealed_pin,
    };
    let mut ctx = world.context();
    let answer = world
        .sign_in
        .verify_ussd_pin(&mut ctx, &admitted, request)
        .await;
    answer.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-084, IDN-111, PRF-022.
#[tokio::test(flavor = "multi_thread")]
async fn the_pin_of_this_line_opens_the_private_pages_once() {
    let world = World::new().await;
    trusted(&world);
    let session = line(&world, LINE).await;
    let right = page(&world, session, LINE);
    let world = answering(world, &right, (PinPurpose::View, PinChannel::Ussd));

    // Another line, another envelope, a signature of a phone, the page of another session.
    let mut moved = right.clone();
    moved.envelope = text(b"another-envelope");
    let mut signed = right.clone();
    signed.signature = Some(text(&[1; 64]));
    let mut bare = right.clone();
    bare.ussd_input = None;
    let taken = page(&world, session, "operator-session-9");
    let other = page(
        &world,
        SessionId::parse("ses_01jv000000e00800000000000a").unwrap(),
        LINE,
    );
    for sealed in [moved, signed, bare, taken, other] {
        let refused = verify(&world, session, sealed).await.unwrap_err();
        assert!(refused.contains("PROOF_INVALID"), "{refused}");
    }
    assert_eq!(state(&world, "way = 'pin'"), "0");

    verify(&world, session, right.clone()).await.unwrap();
    assert_eq!(state(&world, "way = 'pin' AND state = 'active'"), "1");
    let claims = world.answers.claims.lock().unwrap().clone().unwrap();
    assert_eq!(claims.way, IdentityWay::Pin);
    let again = verify(&world, session, right).await.unwrap_err();
    assert!(again.contains("SIGN_IN_FAILED"), "{again}");
    // It approves nothing: no approval exists.
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.approval"), "0");
    // And it makes no payer code, neither for this person nor for another one.
    for party in [PARTY, "pty_01jv000000e00800000000000b"] {
        let refused = payer_code(&world, session, party).await.unwrap_err();
        assert!(refused.contains("DEVICE_NOT_TRUSTED"), "{refused}");
    }
    assert_eq!(
        world.db.ask("SELECT count(*) FROM identity.payer_code"),
        "0"
    );
}

async fn payer_code(world: &World, session: SessionId, party: &str) -> Result<(), String> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(party).unwrap();
    let token = Session::proven(session, party, thumb(&PhoneKey::new()));
    let id = ApprovalId::parse("apr_01jv000000e00800000000000a").unwrap();
    let content = Hash::parse(&"a".repeat(64)).unwrap();
    let act = Code::parse("payer_code").unwrap();
    let approval = Approved::proven(id, Strength::Approve, act, content);
    let channel = kit_contract::Channel::Ussd;
    let principal = Principal::person(cell, channel, Caller::Customer, token, Some(approval));
    let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let until = Instant::from_unix_millis(now + 30_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000003").unwrap();
    let principal = principal.unwrap().on_device(Device {
        id: kit_ids::DeviceId::parse(DEVICE).unwrap(),
        assurance: Assurance::Al2,
    });
    let request = Call::new(principal, until).with_key(key);
    let admitted: Admitted<op::CreatePayerCode> = Admitted::check(&request).unwrap();
    let terms = CreatePayerCodeRequest {
        purpose: IdentityPayerCodePurpose::BalancePrint,
        ceiling: None,
        receiver_id: None,
    };
    let mut ctx = world.context();
    let done = world.sign_in.create_payer_code(&mut ctx, &admitted, terms);
    done.await.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-111.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_of_the_pin_service_for_another_use_or_none_opens_nothing() {
    for said in [
        Some((PinPurpose::Approve, PinChannel::Ussd)),
        Some((PinPurpose::View, PinChannel::App)),
        None,
    ] {
        let world = World::new().await;
        trusted(&world);
        let session = line(&world, LINE).await;
        let sealed = page(&world, session, LINE);
        let world = match said {
            Some(said) => answering(world, &sealed, said),
            // A PIN service that has no answer for this request.
            None => world,
        };
        let refused = verify(&world, session, sealed).await;
        assert!(refused.is_err(), "{said:?}");
        assert_eq!(state(&world, "way = 'pin'"), "0");
    }
}

// Verifies: IDN-122.
#[tokio::test(flavor = "multi_thread")]
async fn the_private_pages_open_only_on_a_clear_allow() {
    let world = World::new().await;
    trusted(&world);
    let session = line(&world, LINE).await;
    let right = page(&world, session, LINE);
    let world = answering(world, &right, (PinPurpose::View, PinChannel::Ussd));
    for word in [None, Some("maybe"), Some("challenge"), Some("hold")] {
        *world.answers.risk.lock().unwrap() = word;
        let refused = verify(&world, session, right.clone()).await.unwrap_err();
        assert!(refused.contains("REFUSED_BY_CHECK"), "{word:?} {refused}");
        assert_eq!(state(&world, "way = 'pin'"), "0");
        // A hold is not offered for a sign-in and ends it, as a refusal does.
        let over = if word == Some("hold") { "1" } else { "0" };
        assert_eq!(state(&world, "end_reason = 'risk'"), over);
    }
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_person_or_a_silent_order_list_opens_no_line() {
    let world = World::new().await;
    trusted(&world);
    let session = line(&world, LINE).await;
    let right = page(&world, session, LINE);
    let world = answering(world, &right, (PinPurpose::View, PinChannel::Ussd));
    let stopped = identity::StopState {
        stopped: identity::Stopped::Full,
        level: identity::ServiceLevel::Normal,
    };
    for said in [None, Some(stopped)] {
        *world.answers.stops.lock().unwrap() = said;
        verify(&world, session, right.clone()).await.unwrap_err();
        assert_eq!(state(&world, "way = 'pin'"), "0");
    }
    assert_eq!(state(&world, "end_reason = 'stop_order'"), "1");
}

/// The content of a loan as the acting part makes it for USSD, with this much paid out.
pub(crate) fn payment(world: &World, amount: u64) -> String {
    let until = (u64::try_from(world.now().unix_millis()).unwrap() / 1000 + 60) * 1000;
    let binding = Binding {
        reference: Reference::read("qte_01jv000000e00800000000000b").unwrap(),
        until: millis(until),
    };
    let money = |units| proofs::Money::new(units, Word::read("ETB").unwrap()).unwrap();
    let facts = proofs::LoanAccept {
        amount: money(amount),
        total: money(amount + 10),
        last_day: Word::read("2030-01-31").unwrap(),
        contract: proofs::Hash::of(b"contract"),
    };
    let content = proofs::content(&facts, &binding, Channel::Ussd).unwrap();
    content.write().unwrap().clone()
}

/// The PIN on the last page that the gateway has written for this content, on this line.
pub(crate) fn last_page(world: &World, content: &str, operator: &str) -> IdentitySealedPin {
    let mut sealed = page(world, SessionId::parse(OTHER).unwrap(), operator);
    sealed.content = text(content.as_bytes());
    sealed
}

const OTHER: &str = "ses_01jv000000e00800000000000a";

pub(crate) async fn approve(
    world: &World,
    operation: &str,
    content: &str,
    sealed: &IdentitySealedPin,
    action: u8,
) -> Result<(), String> {
    let confirmation = IdentityConfirmation::SealedPin(sealed.clone());
    let asked = request(operation, content.as_bytes(), vec![confirmation], action);
    let answer = verified(world, asked).await;
    answer.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-113, IDN-111.
// Example: IDN-113/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_on_ussd_approves_only_the_content_of_the_acting_part_on_the_dialled_line() {
    let world = World::new().await;
    trusted(&world);
    let own = payment(&world, 100);
    let sealed = last_page(&world, &own, LINE);
    let said = (PinPurpose::Approve, PinChannel::Ussd);
    let world = answering_for(world, &sealed, "PIN_PURPOSE_APPROVE", said);
    let refused = |answer: Result<(), String>| {
        let answer = answer.unwrap_err();
        assert!(answer.contains("WLT-0012"), "{answer}");
    };
    let submit = "movement.Submit";
    // Nobody has dialled yet.
    refused(approve(&world, submit, &own, &sealed, 1).await);
    line(&world, LINE).await;
    // The page showed a payment to somebody else, or more.
    refused(approve(&world, submit, &payment(&world, 900), &sealed, 1).await);
    let mut signed = sealed.clone();
    signed.signature = Some(text(&[1; 64]));
    let mut unreleased = sealed.clone();
    unreleased.shown = text(b"another text");
    let mut moved = sealed.clone();
    moved.envelope = text(b"another-envelope");
    let elsewhere = last_page(&world, &own, "operator-session-9");
    for wrong in [signed, unreleased, moved, elsewhere] {
        refused(approve(&world, submit, &own, &wrong, 1).await);
    }
    // One PIN is one proof: not enough where two are needed.
    refused(approve(&world, "movement.Reverse", &own, &sealed, 1).await);
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.evidence"), "0");

    approve(&world, submit, &own, &sealed, 1).await.unwrap();
    assert_eq!(state(&world, "way = 'pin'"), "0");
    let again = approve(&world, submit, &own, &sealed, 2).await;
    let again = again.unwrap_err();
    assert!(
        again.contains("ApprovalUsed") || again.contains("WLT-1391"),
        "{again}"
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.evidence"), "1");
}

// Verifies: IDN-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_of_the_pin_service_for_the_app_or_for_viewing_approves_nothing() {
    for said in [
        (PinPurpose::View, PinChannel::Ussd),
        (PinPurpose::Approve, PinChannel::App),
    ] {
        let world = World::new().await;
        trusted(&world);
        let own = payment(&world, 100);
        let sealed = last_page(&world, &own, LINE);
        let world = answering_for(world, &sealed, "PIN_PURPOSE_APPROVE", said);
        line(&world, LINE).await;
        let answer = approve(&world, "movement.Submit", &own, &sealed, 1).await;
        let answer = answer.unwrap_err();
        assert!(answer.contains("WLT-0012"), "{answer}");
        assert_eq!(world.db.ask("SELECT count(*) FROM identity.evidence"), "0");
    }
}
