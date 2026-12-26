// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sign-in to the business portal: by passkey and by the scanned code, and what is refused.

use aws_lc_rs::digest::{SHA256, digest};
use identity::{AddProofRequest, AnswerApprovalRequest, CompleteSignInRequest, IdentityAnswer};
use identity::{IdentityBrowserStart, IdentityPasskeyAnswer, IdentityProof, IdentityProofRequest};
use identity::{IdentityProofSource, IdentitySignInStart, IdentityWay, RenewTokenRequest};
use identity::{ScanWebCodeRequest, ScanWebCodeResponse, Settings, SignOutRequest, op};
use kit_contract::Channel;
use kit_contract::{Admitted, Approved, Assurance, Call, Caller, Code, Device, Hash, Principal};
use kit_contract::{Session, Strength, Token, UuidText};
use kit_ids::CellId;
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};

use crate::passkeys::{Authenticator, add, addition, asking, base64, number};
use crate::phone::{Phone, finger, trusted};
use crate::sessions::{asked, sign_in, thumb};
use crate::world::{CELL, DEVICE, ORIGIN, PARTY, PhoneKey, World, hex, public};

pub(crate) struct Portal {
    pub(crate) world: World,
    pub(crate) phone: Phone,
    pub(crate) app: SessionId,
}

pub(crate) async fn portal() -> Portal {
    let world = World::new().await;
    let phone = trusted(&world);
    let app = sign_in(&world, &phone).await;
    Portal { world, phone, app }
}

async fn browser(world: &World, key: &PhoneKey) -> (SessionId, Token) {
    let start = IdentitySignInStart::Browser(IdentityBrowserStart {
        public_key: base64(&key.public()),
    });
    let answer = world.start(start).await;
    (answer.session_id, answer.web_code.unwrap())
}

pub(crate) fn with(
    session: SessionId,
    passkey: Option<IdentityPasskeyAnswer>,
) -> CompleteSignInRequest {
    CompleteSignInRequest {
        session_id: session,
        confirmation: None,
        passkey,
        replaced_device_id: None,
    }
}

pub(crate) async fn finish(
    world: &World,
    request: CompleteSignInRequest,
) -> Result<identity::CompleteSignInResponse, String> {
    // What the request layer hands on: the key that signed the pass, if it checked one.
    let checked = world.answers.browser_key.lock().unwrap().clone();
    let mut principal = Principal::public(CellId::parse(CELL).unwrap(), Channel::Business);
    if let Some(key) = checked {
        let print: proofs::Hash = proofs::Word::read(&key).unwrap();
        let print = crate::world::hex(print.as_bytes());
        principal = principal.signed_by_browser(kit_contract::Hash::parse(&print).unwrap());
    }
    let soon = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis() + 10_000;
    let soon = kit_ids::Instant::from_unix_millis(soon).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    let call = Call::new(principal, soon).with_key(key);
    let admitted = Admitted::<op::CompleteSignIn>::check(&call).unwrap();
    let mut ctx = world.context();
    let answer = world
        .sign_in
        .complete_sign_in(&mut ctx, &admitted, request)
        .await;
    answer.map_err(|halt| format!("{halt:?}"))
}

pub(crate) async fn enrolled(portal: &Portal) -> Authenticator {
    let passkey = Authenticator::new(1);
    let number = number(&portal.world, portal.app).await.unwrap();
    let request = addition(&passkey, &number, ORIGIN);
    let own = (portal.app, &portal.phone.phone_key);
    add(&portal.world, own, 1, request).await.unwrap();
    passkey
}

/// A new browser that answers its number with this counter.
pub(crate) async fn by_passkey(
    world: &World,
    passkey: &Authenticator,
    key: &PhoneKey,
    (origin, counter): (&str, u32),
) -> (SessionId, Result<identity::CompleteSignInResponse, String>) {
    let (session, _) = browser(world, key).await;
    let fresh = number(world, session).await.unwrap();
    let answer = passkey.answer(&fresh, origin, counter);
    (session, finish(world, with(session, Some(answer))).await)
}

async fn renew(world: &World, session: SessionId, key: &PhoneKey) -> Result<(), String> {
    let admitted = asked::<op::RenewToken>(session, PARTY, key);
    let mut ctx = world.context();
    let request = RenewTokenRequest {};
    let answer = world
        .sign_in
        .renew_token(&mut ctx, &admitted, request)
        .await;
    answer.map(drop).map_err(|halt| format!("{halt:?}"))
}

/// The request layer has checked the signature of the key that began this sign-in.
fn sign_as_browser(world: &World, session: SessionId) {
    let key = world.db.ask(&format!(
        "SELECT thumbprint FROM identity.web_sign_in WHERE session_id = '{}'",
        uuid::of(session)
    ));
    *world.answers.browser_key.lock().unwrap() = Some(key);
}

fn state(world: &World, session: SessionId) -> String {
    world.db.ask(&format!(
        "SELECT state || ' ' || coalesce(end_reason, '') FROM identity.session
         WHERE id = '{}'",
        uuid::of(session)
    ))
}

mod uuid {
    pub(super) fn of(session: kit_ids::SessionId) -> String {
        crate::world::hex(&session.to_bytes())
    }
}

// Verifies: ARC-087, IDN-025.
#[test]
fn no_other_public_operation_learns_which_browser_key_signed() {
    let print = kit_contract::Hash::parse(&"ab".repeat(32)).unwrap();
    let principal = Principal::public(CellId::parse(CELL).unwrap(), Channel::Business)
        .signed_by_browser(print.clone());
    let soon = kit_ids::Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    let call = Call::new(principal, soon).with_key(key);
    let scanned = Admitted::<op::CompleteSignIn>::check(&call).unwrap();
    assert_eq!(scanned.principal().browser_key(), Some(&print));
    let other = Admitted::<op::StartSignIn>::check(&call).unwrap();
    assert_eq!(other.principal().browser_key(), None);
}

// Verifies: IDN-025, IDN-092.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_opens_a_browser_session_that_is_bound_to_its_key() {
    let portal = portal().await;
    let passkey = enrolled(&portal).await;
    let world = &portal.world;
    let key = PhoneKey::new();
    let (session, answer) = by_passkey(world, &passkey, &key, (ORIGIN, 2)).await;
    let answer = answer.unwrap();
    assert_eq!(answer.session.way, Some(IdentityWay::Key));
    assert_eq!(answer.session.device_id, None);
    let claims = world.answers.claims.lock().unwrap().clone().unwrap();
    assert_eq!(claims.key, key.thumbprint());
    assert_eq!(claims.device, None);

    renew(world, session, &key).await.unwrap();
    // The approval of money never comes from this session: there is no key that signs content.
    let admitted = asked::<op::SignOut>(session, PARTY, &key);
    let mut ctx = world.context();
    let left = world
        .sign_in
        .sign_out(&mut ctx, &admitted, SignOutRequest {})
        .await;
    left.unwrap();
    assert_eq!(state(world, session), "ended signed_out");
    let after = renew(world, session, &key).await.unwrap_err();
    assert!(after.contains("SIGNED_OUT"), "{after}");

    let (stolen, answer) = by_passkey(world, &passkey, &key, (ORIGIN, 3)).await;
    answer.unwrap();
    let refused = renew(world, stolen, &PhoneKey::new()).await.unwrap_err();
    assert!(refused.contains("DEVICE_NOT_TRUSTED"), "{refused}");
    assert_eq!(state(world, stolen), "ended risk");

    // A removed passkey takes its sessions with it.
    let (open, answer) = by_passkey(world, &passkey, &PhoneKey::new(), (ORIGIN, 4)).await;
    answer.unwrap();
    let admitted = asking::<op::RemovePasskey>(portal.app, &portal.phone.phone_key, None);
    let request = identity::RemovePasskeyRequest {
        credential_id: passkey.credential(),
    };
    let removed = world
        .sign_in
        .remove_passkey(&mut ctx, &admitted, request)
        .await;
    removed.unwrap();
    assert_eq!(state(world, open), "ended device_removed");
    let (_, gone) = by_passkey(world, &passkey, &PhoneKey::new(), (ORIGIN, 5)).await;
    assert!(gone.unwrap_err().contains("PASSKEY_INVALID"));
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_passkey_answer_opens_nothing() {
    let portal = portal().await;
    let passkey = enrolled(&portal).await;
    let world = &portal.world;
    let key = PhoneKey::new();
    let (_, first) = by_passkey(world, &passkey, &key, (ORIGIN, 7)).await;
    first.unwrap();

    let mut elsewhere = Authenticator::new(1);
    elsewhere.site = "other.example";
    // The same name, but the key of somebody else.
    let impostor = Authenticator::new(1);
    let unknown = Authenticator::new(2);
    for (authenticator, origin, counter) in [
        (&passkey, "https://other.example", 8),
        (&impostor, ORIGIN, 8),
        (&unknown, ORIGIN, 8),
        (&elsewhere, ORIGIN, 8),
    ] {
        let (session, answer) = by_passkey(world, authenticator, &key, (origin, counter)).await;
        let refused = answer.unwrap_err();
        assert!(refused.contains("PASSKEY_INVALID"), "{counter}: {refused}");
        assert_eq!(state(world, session), "starting");
    }

    // The number of another sign-in, and a number a second time.
    let (other, _) = browser(world, &key).await;
    let theirs = number(world, other).await.unwrap();
    let (session, _) = browser(world, &key).await;
    let answer = passkey.answer(&theirs, ORIGIN, 9);
    let refused = finish(world, with(session, Some(answer)))
        .await
        .unwrap_err();
    assert!(refused.contains("PASSKEY_INVALID"), "{refused}");
    let answer = passkey.answer(&theirs, ORIGIN, 9);
    finish(world, with(other, Some(answer))).await.unwrap();
    let answer = passkey.answer(&theirs, ORIGIN, 10);
    finish(world, with(other, Some(answer))).await.unwrap_err();

    // By hand: no browser session without a proof of this transaction.
    let activate = format!(
        "UPDATE identity.session SET state = 'active', way = 'key', key = '{}',
         party_id = '{}', signed_in_at = now(), sign_in_evidence = 'x'
         WHERE id = '{}'",
        key.thumbprint(),
        crate::phone::row_id(PARTY),
        uuid::of(session)
    );
    let answer = world.attempt(&activate).unwrap_err();
    assert!(
        answer.contains("WC003: no proof for this browser"),
        "{answer}"
    );
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_counter_that_does_not_rise_ends_the_passkey() {
    for copied in [7, 6, 0] {
        let portal = portal().await;
        let passkey = enrolled(&portal).await;
        let world = &portal.world;
        let key = PhoneKey::new();
        let (_, first) = by_passkey(world, &passkey, &key, (ORIGIN, 7)).await;
        first.unwrap();
        // An old answer that was read on the way ends nothing.
        let (other, _) = browser(world, &key).await;
        let fresh = number(world, other).await.unwrap();
        let replayed = passkey.answer(&fresh, ORIGIN, copied);
        let (late, _) = browser(world, &key).await;
        finish(world, with(late, Some(replayed))).await.unwrap_err();
        let (_, good) = by_passkey(world, &passkey, &key, (ORIGIN, 8)).await;
        good.unwrap();

        let (_, answer) = by_passkey(world, &passkey, &key, (ORIGIN, copied)).await;
        answer.unwrap_err();
        let (_, gone) = by_passkey(world, &passkey, &key, (ORIGIN, 20)).await;
        assert!(gone.unwrap_err().contains("PASSKEY_INVALID"), "{copied}");
        let state = world.db.ask("SELECT state FROM identity.passkey");
        assert_eq!(state, "removed", "{copied}");
    }
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_without_a_counter_keeps_working() {
    let portal = portal().await;
    let mut passkey = Authenticator::new(1);
    passkey.first = 0;
    let fresh = number(&portal.world, portal.app).await.unwrap();
    let request = addition(&passkey, &fresh, ORIGIN);
    let own = (portal.app, &portal.phone.phone_key);
    add(&portal.world, own, 1, request).await.unwrap();
    for _ in 0..3 {
        let key = PhoneKey::new();
        let (_, answer) = by_passkey(&portal.world, &passkey, &key, (ORIGIN, 0)).await;
        answer.unwrap();
    }
}

// Verifies: IDN-092.
// Verifies: SCR-072.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_browser_session_ends() {
    let portal = portal().await;
    let passkey = enrolled(&portal).await;
    let world = portal.world.settle(Settings {
        web_idle_seconds: 1,
        ..Settings::default()
    });
    let key = PhoneKey::new();
    let (session, answer) = by_passkey(&world, &passkey, &key, (ORIGIN, 2)).await;
    answer.unwrap();
    std::thread::sleep(core::time::Duration::from_millis(1200));
    let refused = renew(&world, session, &key).await.unwrap_err();
    assert!(refused.contains("SIGNED_OUT"), "{refused}");
    assert_eq!(state(&world, session), "ended expired");
}

async fn scan(portal: &Portal, code: &Token) -> Result<ScanWebCodeResponse, String> {
    let admitted = asking::<op::ScanWebCode>(portal.app, &portal.phone.phone_key, None);
    let request = ScanWebCodeRequest { code: code.clone() };
    let mut ctx = portal.world.context();
    let sign_in = &portal.world.sign_in;
    let answer = sign_in.scan_web_code(&mut ctx, &admitted, request).await;
    answer.map_err(|halt| format!("{halt:?}"))
}

/// The number that the page of the browser shows.
async fn shows(world: &World, session: SessionId) -> Result<Option<Token>, String> {
    let request = AddProofRequest {
        session_id: session,
        proof: IdentityProof::Request(IdentityProofRequest {
            source: IdentityProofSource::WebScan,
        }),
    };
    let admitted = public::<op::AddProof>();
    let mut ctx = world.context();
    let answer = world.sign_in.add_proof(&mut ctx, &admitted, request).await;
    answer
        .map(|answer| answer.progress.web_number)
        .map_err(|halt| format!("{halt:?}"))
}

/// Allows with this number; the request layer has checked the approval of this content.
async fn allow(
    portal: &Portal,
    question: &ScanWebCodeResponse,
    chosen: Option<Token>,
    (session, key): (SessionId, &PhoneKey),
) -> Result<(), String> {
    let identity::IdentityConfirmation::Evidence(evidence) =
        finger(key, session, question.expires_at)
    else {
        unreachable!()
    };
    let evidence = crate::phone::bytes(&evidence);
    *portal.world.answers.evidence.lock().unwrap() = Some(evidence);
    let content = crate::phone::bytes(&question.content);
    let hash = Hash::parse(&hex(digest(&SHA256, &content).as_ref())).unwrap();
    let act = Code::parse("sign_in").unwrap();
    let approval = Approved::proven(question.approval_id, Strength::Approve, act, hash);
    answer(portal, question.approval_id, chosen, Some(approval)).await
}

async fn answer(
    portal: &Portal,
    approval_id: ApprovalId,
    web_number: Option<Token>,
    approval: Option<Approved>,
) -> Result<(), String> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let token = Session::proven(portal.app, party, thumb(&portal.phone.phone_key));
    let channel = kit_contract::Channel::App;
    let allowing = approval.is_some();
    let principal = Principal::person(cell, channel, Caller::Customer, token, approval).unwrap();
    let principal = principal.on_device(Device {
        id: kit_ids::DeviceId::parse(DEVICE).unwrap(),
        assurance: Assurance::Al2,
    });
    let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let until = Instant::from_unix_millis(now + 30_000).unwrap();
    let repeat = UuidText::parse("01890000-0000-7000-8000-000000000002").unwrap();
    let request = Call::new(principal, until).with_key(repeat);
    let admitted: Admitted<op::AnswerApproval> = Admitted::check(&request).unwrap();
    let request = AnswerApprovalRequest {
        approval_id,
        answer: if allowing {
            IdentityAnswer::Allow
        } else {
            IdentityAnswer::Deny
        },
        web_number,
    };
    let mut ctx = portal.world.context();
    let done = portal
        .world
        .sign_in
        .answer_approval(&mut ctx, &admitted, request);
    done.await.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: IDN-090, IDN-091, IDN-092, IDN-094.
// Example: IDN-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_scanned_code_needs_the_number_of_the_page_and_the_signature_of_the_phone() {
    let portal = portal().await;
    let world = &portal.world;
    let key = PhoneKey::new();
    let (session, code) = browser(world, &key).await;
    // 128 random bits.
    assert_eq!(code.as_str().len(), 22);
    assert_eq!(shows(world, session).await, Ok(None));
    let early = finish(world, with(session, None)).await.unwrap_err();
    assert!(early.contains("WEB_SIGN_IN_FAILED"), "{early}");

    *world.answers.no_browser.lock().unwrap() = true;
    let unnamed = scan(&portal, &code).await.unwrap_err();
    assert!(unnamed.contains("WEB_SIGN_IN_FAILED"), "{unnamed}");
    *world.answers.no_browser.lock().unwrap() = false;

    let question = scan(&portal, &code).await.unwrap();
    let number = shows(world, session).await.unwrap().unwrap();
    assert!(question.numbers.contains(&number));
    let twice = scan(&portal, &code).await.unwrap_err();
    assert!(twice.contains("WEB_SIGN_IN_FAILED"), "{twice}");

    // Signed by another key: not the word of this phone.
    let stranger = PhoneKey::new();
    let own = Some(number.clone());
    let forged = allow(&portal, &question, own.clone(), (session, &stranger)).await;
    forged.unwrap_err();
    let early = finish(world, with(session, None)).await.unwrap_err();
    assert!(early.contains("WEB_SIGN_IN_FAILED"), "{early}");
    let by_hand = format!(
        "UPDATE identity.web_sign_in SET evidence = 'x' WHERE session_id = '{}'",
        uuid::of(session)
    );
    let refused = world.attempt(&by_hand).unwrap_err();
    assert!(refused.contains("WC003: no yes of the phone"), "{refused}");

    let phone = &portal.phone.approval_key;
    allow(&portal, &question, own, (session, phone))
        .await
        .unwrap();
    // Without the signature of the browser key nothing opens, nor with that of another key.
    for checked in [None, Some(PhoneKey::new().thumbprint())] {
        *world.answers.browser_key.lock().unwrap() = checked;
        let unsigned = finish(world, with(session, None)).await.unwrap_err();
        assert!(unsigned.contains("WEB_SIGN_IN_FAILED"), "{unsigned}");
        assert_eq!(state(world, session), "starting");
    }
    sign_as_browser(world, session);
    let answer = finish(world, with(session, None)).await.unwrap();
    assert_eq!(answer.session.way, Some(IdentityWay::Code));
    finish(world, with(session, None)).await.unwrap_err();
    let used = "SELECT state FROM identity.approval_state ORDER BY no DESC LIMIT 1";
    assert_eq!(world.db.ask(used), "used");
    renew(world, session, &key).await.unwrap();
}

// Verifies: IDN-090, IDN-091.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_number_a_no_and_an_old_code_end_the_sign_in() {
    let portal = portal().await;
    let world = &portal.world;
    let key = PhoneKey::new();
    let phone = &portal.phone.approval_key;
    let (session, code) = browser(world, &key).await;
    let question = scan(&portal, &code).await.unwrap();
    let number = shows(world, session).await.unwrap().unwrap();
    let wrong = question.numbers.iter().find(|n| **n != number).cloned();
    let refused = allow(&portal, &question, wrong, (session, phone)).await;
    let refused = refused.unwrap_err();
    assert!(refused.contains("WEB_SIGN_IN_FAILED"), "{refused}");
    assert_eq!(state(world, session), "ended failed");
    let again = allow(&portal, &question, Some(number), (session, phone)).await;
    again.unwrap_err();
    finish(world, with(session, None)).await.unwrap_err();
    shows(world, session).await.unwrap_err();

    let (session, code) = browser(world, &key).await;
    let question = scan(&portal, &code).await.unwrap();
    answer(&portal, question.approval_id, None, None)
        .await
        .unwrap();
    assert_eq!(state(world, session), "ended failed");

    let world = portal.world.settle(Settings {
        web_sign_in_seconds: 1,
        ..Settings::default()
    });
    let portal = Portal { world, ..portal };
    let (_, code) = browser(&portal.world, &key).await;
    std::thread::sleep(core::time::Duration::from_millis(1200));
    let late = scan(&portal, &code).await.unwrap_err();
    assert!(late.contains("WEB_SIGN_IN_FAILED"), "{late}");
    let rescan = "UPDATE identity.web_sign_in SET number = 11 WHERE party_id IS NOT NULL";
    let refused = portal.world.attempt(rescan).unwrap_err();
    assert!(
        refused.contains("WC003: code is good for one scan"),
        "{refused}"
    );
}

// Verifies: IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_no_is_taken_while_the_stop_orders_cannot_be_read() {
    let portal = portal().await;
    let world = &portal.world;
    let key = PhoneKey::new();
    let (session, code) = browser(world, &key).await;
    let question = scan(&portal, &code).await.unwrap();
    *world.answers.stops.lock().unwrap() = None;
    answer(&portal, question.approval_id, None, None)
        .await
        .unwrap();
    assert_eq!(state(world, session), "ended failed");
    let no = "SELECT count(*) FROM identity.signal
              WHERE kind = 'approval_refused' AND approval_id IS NOT NULL";
    assert_eq!(world.db.ask(no), "1");
}
