// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A new phone: what makes it trusted, what never does, and its removal.

use identity::{AddProofRequest, CompleteSignInRequest, CompleteSignInResponse};
use identity::{IdentityConfirmation, IdentityDeviceState, IdentityError as E, IdentityFaceCheck};
use identity::{IdentityPath, IdentityProof, IdentitySealedPin, IdentitySignInStart, op};
use identity::{ListDevicesRequest, RegisterDeviceRequest, RegisterDeviceResponse};
use identity::{RemoveDeviceRequest, SendCodeRequest};
use kit_contract::testing::admitted;
use kit_contract::{Base64, Caller, Halt, PersonalText, Token};
use kit_ids::{DeviceId, SessionId};
use pin_fake::PinFake;
use proofs::{Algorithm, Common, Draft, Env, PinChannel, PinProof, PinPurpose, PinWay};
use proofs::{SignedBytes, Word};

use crate::phone::{Phone, active, base64, bytes, complete, finger, row_id, trusted};
use crate::pin::{pin_service, text};
use crate::sessions::{asked, renew, sign_in};
use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, public, shown};

pub(crate) const NUMBER: &str = "+999700000001";
const ENVELOPE: &[u8] = b"new-envelope";

/// A sign-in by number with its phone, the code and the face check.
pub(crate) struct Joining {
    pub(crate) session: SessionId,
    pub(crate) keys: Phone,
    pub(crate) registered: RegisterDeviceResponse,
}

pub(crate) async fn start_by_number<P: Send + Sync>(
    world: &World<P>,
    number: &str,
) -> (SessionId, kit_ids::Instant) {
    let start = IdentitySignInStart::Phone(PersonalText::new(number.to_owned()));
    let answer = world.start(start).await;
    (answer.session_id, answer.expires_at)
}

pub(crate) async fn register<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
    session: SessionId,
    keys: &Phone,
) -> Result<RegisterDeviceResponse, Halt<E>> {
    let public_of = |key: &PhoneKey| Base64::parse(&base64(&key.public())).unwrap();
    let label = |text: &str| PersonalText::new(text.to_owned());
    let request = RegisterDeviceRequest {
        session_id: session,
        phone_key: public_of(&keys.phone_key),
        phone_key_proof: Base64::parse("aGFyZHdhcmU=").unwrap(),
        approval_key: Some(public_of(&keys.approval_key)),
        name: label("My phone"),
        model: label("Model 2"),
        system: label("System 15"),
        first_entry_hash: None,
    };
    let admitted = public::<op::RegisterDevice>();
    world
        .sign_in
        .register_device(&mut world.context(), &admitted, request)
        .await
}

pub(crate) async fn code<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
    session: SessionId,
) {
    let admitted = public::<op::SendCode>();
    let request = SendCodeRequest {
        purpose: identity::IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    let mut context = world.context();
    world
        .sign_in
        .send_code(&mut context, &admitted, request)
        .await
        .unwrap();
    let code = world.answers.codes.lock().unwrap().last().unwrap().clone();
    add_proof(
        world,
        session,
        IdentityProof::SmsCode(Token::parse(&code).unwrap()),
    )
    .await
    .unwrap();
}

pub(crate) async fn add_proof<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
    session: SessionId,
    proof: IdentityProof,
) -> Result<identity::AddProofResponse, Halt<E>> {
    let admitted = public::<op::AddProof>();
    let request = AddProofRequest {
        session_id: session,
        proof,
    };
    let mut context = world.context();
    world
        .sign_in
        .add_proof(&mut context, &admitted, request)
        .await
}

pub(crate) fn face() -> IdentityProof {
    IdentityProof::Face(IdentityFaceCheck {
        check_ref: Token::parse("check-1").unwrap(),
    })
}

/// Everything before the PIN.
pub(crate) async fn joining(world: &World) -> Joining {
    let (session, _) = start_by_number(world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    let registered = register(world, session, &keys).await.unwrap();
    code(world, session).await;
    add_proof(world, session, face()).await.unwrap();
    Joining {
        session,
        keys,
        registered,
    }
}

fn content_of(joining: &Joining) -> Vec<u8> {
    crate::phone::unbase64(joining.registered.content.as_str())
}

pub(crate) fn sealed(joining: &Joining) -> IdentityConfirmation {
    let (content, shown) = (content_of(joining), shown());
    let signed = SignedBytes::new(&cell(), &content, shown.as_bytes());
    IdentityConfirmation::SealedPin(IdentitySealedPin {
        envelope: text(ENVELOPE),
        content: text(&content),
        shown: text(shown.as_bytes()),
        signature: Some(text(&joining.keys.phone_key.sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    })
}

/// The PIN service that answers the request of this new phone, with exactly its proofs.
pub(crate) fn with_pin(world: World, joining: &Joining) -> World {
    with_pins(world, &[joining])
}

pub(crate) fn with_pins(world: World, joinings: &[&Joining]) -> World {
    let (service, keys) = pin_service();
    let script: Vec<String> = joinings
        .iter()
        .flat_map(|joining| {
            [
                sample(&world, &service, joining),
                end_sample(&world, joining),
            ]
        })
        .collect();
    let script = format!("[{}]", script.join(","));
    world.again(PinFake::new(&script).unwrap(), keys)
}

/// The PIN service forgets the phone.
fn end_sample(world: &World, joining: &Joining) -> String {
    let person = world.answers.person.lock().unwrap().clone();
    let key = joining.keys.phone_key.thumbprint();
    let device = joining.registered.device_id;
    format!(
        r#"{{ "name": "end {device}", "operation": "EndPhone", "caller": "system",
        "request": {{"partyId": "{person}", "phoneKey": "{key}"}},
        "answer": {{"phoneKey": "{key}"}} }}"#
    )
}

fn sample(world: &World, service: &PhoneKey, joining: &Joining) -> String {
    let person = world.answers.person.lock().unwrap().clone();
    let device = joining.registered.device_id.to_string();
    let (content, shown) = (content_of(joining), shown());
    let signed = SignedBytes::new(&cell(), &content, shown.as_bytes());
    let millis = u64::try_from(world.now().unix_millis()).unwrap();
    let at = |millis| proofs::Instant::from_millis(millis).unwrap();
    let common = Common {
        iss: Word::read("pin").unwrap(),
        aud: vec![Word::read("identity").unwrap()],
        cell: cell(),
        env: Env::Test,
        iat: at(millis),
        exp: at(millis + 300_000),
        jti: Word::read("proof-2").unwrap(),
    };
    let body = PinProof {
        subject: Word::read(&person).unwrap(),
        purpose: PinPurpose::Approve,
        signed_hash: signed.hash(),
        channel: PinChannel::App,
        device: Word::read(&device).unwrap(),
        set_at: at(millis - 1_000),
        set_by: PinWay::First,
    };
    let kid = Word::read("pin-1").unwrap();
    let draft = Draft::new(Algorithm::Es256, &kid, &common, &body).unwrap();
    let signature = service.sign(draft.bytes());
    let proof = base64(draft.sign(&signature).unwrap().as_str().as_bytes());
    format!(
        r#"{{ "name": "{device}", "operation": "CheckPin", "caller": "system",
        "request": {{"partyId": "{person}", "purpose": "PIN_PURPOSE_APPROVE",
        "maker": {{"phone": {{"deviceId": "{device}", "phoneKey": "{}"}}}},
        "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}},
        "proofs": [{{"kind": "PIN_PROOF_KIND_NUMBER"}},
            {{"kind": "PIN_PROOF_KIND_FACE", "proof": "{}"}}]}},
        "answer": {{"pinProof": "{proof}"}}, "varies": ["pinProof"] }}"#,
        joining.keys.phone_key.thumbprint(),
        base64(ENVELOPE),
        base64(&content),
        base64(shown.as_bytes()),
        base64(crate::world::FACE),
    )
}

pub(crate) async fn finish(
    world: &World,
    joining: &Joining,
    replaced: Option<DeviceId>,
) -> Result<CompleteSignInResponse, Halt<E>> {
    let request = CompleteSignInRequest {
        session_id: joining.session,
        confirmation: Some(sealed(joining)),
        passkey: None,
        replaced_device_id: replaced,
    };
    let admitted = public::<op::CompleteSignIn>();
    world
        .sign_in
        .complete_sign_in(&mut world.context(), &admitted, request)
        .await
}

pub(crate) fn module_error<T: core::fmt::Debug>(answer: Result<T, Halt<E>>) -> E {
    match answer {
        Err(Halt::Module(error)) => error,
        other => panic!("not refused by the module: {other:?}"),
    }
}

pub(crate) fn count<P>(world: &World<P>, what: &str) -> String {
    let query = format!("SELECT count(*) FROM identity.{what}");
    world.db.ask(&query)
}

pub(crate) async fn remove(world: &World, device: DeviceId) -> identity::RemoveDeviceResponse {
    let admitted = admitted::<op::RemoveDevice>(Caller::Staff).unwrap();
    let request = RemoveDeviceRequest { device_id: device };
    let mut context = world.context();
    world
        .sign_in
        .remove_device(&mut context, &admitted, request)
        .await
        .unwrap()
}

// Verifies: IDN-031, IDN-034, IDN-042.
#[tokio::test]
async fn code_face_and_pin_make_a_new_phone_trusted_and_removal_ends_it() {
    let world = World::new().await;
    trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    let answer = finish(&world, &joining, None).await.unwrap();
    assert_eq!(answer.session.path, IdentityPath::NewDevice);
    handed_to_the_guard(&world, &joining);
    assert_eq!(count(&world, "device WHERE state = 'trusted'"), "2");
    assert_eq!(count(&world, "pending_phone"), "0");
    assert_eq!(count(&world, "access WHERE cooling_off_until > now()"), "1");
    let list = ListDevicesRequest {
        party_id: Some(kit_ids::PartyId::parse(PARTY).unwrap()),
        page_size: Some(1),
        page_token: None,
    };
    let admitted = admitted::<op::ListDevices>(Caller::Staff).unwrap();
    let mut context = world.context();
    let listed = world.sign_in.list_devices(&mut context, &admitted, list);
    let listed = listed.await.unwrap();
    assert!(listed.next_page_token.is_some());
    assert_eq!(listed.devices[0].id, joining.registered.device_id);
    assert!(listed.devices[0].last_used_at.is_some() && listed.devices[0].can_confirm);

    let removed = remove(&world, joining.registered.device_id).await;
    assert_eq!(removed.device.state, IdentityDeviceState::Removed);
    remove(&world, joining.registered.device_id).await;
    assert_eq!(active(&world), "0");
    assert_eq!(count(&world, "device_key WHERE ended_at IS NULL"), "2");
    // The removed phone neither signs in nor comes back with its keys.
    let device = joining.registered.device_id;
    let (session, until) = {
        let answer = world.start(IdentitySignInStart::DeviceId(device)).await;
        (answer.session_id, answer.expires_at)
    };
    let again = finger(&joining.keys.approval_key, session, until);
    assert_eq!(
        module_error(complete(&world, session, again).await),
        E::DeviceNotTrusted
    );
    let second = self::joining_with(&world, joining.keys).await;
    let world = with_pin(world, &second);
    assert_eq!(
        module_error(finish(&world, &second, None).await),
        E::ProofInvalid
    );
    assert_eq!(count(&world, "device"), "2");
}

/// The guard got both keys of the new phone, once, with the confirmation by PIN that names
/// them.
fn handed_to_the_guard(world: &World, joining: &Joining) {
    let enrolled = world.answers.enrolled.lock().unwrap().clone();
    let [given] = enrolled.as_slice() else {
        panic!("one enrolment, not {}", enrolled.len());
    };
    let keys = &joining.keys;
    assert_eq!(bytes(&given.phone_key), keys.phone_key.public());
    let approval = given.approval_key.as_ref().map(bytes);
    assert_eq!(approval, Some(keys.approval_key.public()));
    assert_eq!(given.key, keys.phone_key.thumbprint());
    assert!(given.pin_proof.is_some());
    assert_eq!(bytes(&given.shown), shown().as_bytes());
    assert_eq!(bytes(&given.challenge).len(), 32);
    assert_eq!(bytes(&given.signature).len(), 64);
}

pub(crate) async fn joining_with(world: &World, keys: Phone) -> Joining {
    let (session, _) = start_by_number(world, NUMBER).await;
    let registered = register(world, session, &keys).await.unwrap();
    code(world, session).await;
    add_proof(world, session, face()).await.unwrap();
    Joining {
        session,
        keys,
        registered,
    }
}

// Verifies: IDN-026, IDN-029, IDN-031.
#[tokio::test]
async fn a_stolen_code_alone_registers_nothing() {
    let world = World::new().await;
    trusted(&world);
    let (session, _) = start_by_number(&world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    let registered = register(&world, session, &keys).await.unwrap();
    // Two registrations in one sign-in: the first stays.
    let other = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    assert_eq!(
        module_error(register(&world, session, &other).await),
        E::ProofInvalid
    );
    code(&world, session).await;
    let joining = Joining {
        session,
        keys,
        registered,
    };
    let answer = module_error(finish(&world, &joining, None).await);
    assert!(matches!(answer, E::MoreProofNeeded { .. }));
    // No PIN, no lookup, no phone.
    assert_eq!(
        world
            .answers
            .lookups
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    assert_eq!(count(&world, "device"), "1");
    assert_eq!(count(&world, "device_key"), "2");
}

// Verifies: IDN-026.
#[tokio::test]
async fn the_key_of_one_phone_serves_no_second_person() {
    let world = World::new().await;
    let known = trusted(&world);
    let other = row_id("pty_01jv000000e00800000000000b");
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{other}')"
    ));
    *world.answers.person.lock().unwrap() = "pty_01jv000000e00800000000000b".to_owned();
    let stolen = Phone {
        phone_key: known.phone_key,
        approval_key: PhoneKey::new(),
    };
    let joining = joining_with(&world, stolen).await;
    // The PIN service accepts the second person: the database refuses the known key.
    let world = with_pin(world, &joining);
    assert_eq!(
        module_error(finish(&world, &joining, None).await),
        E::ProofInvalid
    );
    assert_eq!(
        count(&world, &format!("device WHERE party_id = '{other}'")),
        "0"
    );
}

// Verifies: IDN-041.
#[tokio::test]
async fn beyond_the_limit_a_phone_is_named_that_goes() {
    let world = World::new().await;
    trusted(&world);
    let settings = identity::Settings {
        max_devices: 1,
        ..identity::Settings::default()
    };
    let world = world.settle(settings);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    let old = DeviceId::parse(DEVICE).unwrap();
    let refused = module_error(finish(&world, &joining, None).await);
    assert_eq!(
        refused,
        E::DeviceLimit {
            device_ids: vec![old]
        }
    );
    assert_eq!(count(&world, "device"), "1");
    finish(&world, &joining, Some(old)).await.unwrap();
    assert_eq!(count(&world, "device WHERE state = 'trusted'"), "1");
    assert_eq!(
        count(&world, "device WHERE removed_reason = 'replaced'"),
        "1"
    );
}

// Verifies: IDN-031.
#[tokio::test]
async fn known_and_unknown_numbers_get_the_same_answers() {
    let world = World::new().await;
    trusted(&world);
    let mut seen = Vec::new();
    for number in [NUMBER, "+999700000002"] {
        let (session, _) = start_by_number(&world, number).await;
        let keys = Phone {
            phone_key: PhoneKey::new(),
            approval_key: PhoneKey::new(),
        };
        let registered = register(&world, session, &keys).await.unwrap();
        code(&world, session).await;
        let joining = Joining {
            session,
            keys,
            registered,
        };
        seen.push(module_error(finish(&world, &joining, None).await));
        *world.answers.face.lock().unwrap() = false;
        seen.push(module_error(add_proof(&world, session, face()).await));
    }
    assert_eq!(seen[..2], seen[2..]);
    assert_eq!(
        world
            .answers
            .lookups
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

// Verifies: IDN-041.
#[tokio::test]
async fn two_registrations_at_once_stay_within_the_limit() {
    let world = World::new().await;
    trusted(&world);
    let world = world.settle(identity::Settings {
        max_devices: 2,
        ..identity::Settings::default()
    });
    let (first, second) = (joining(&world).await, joining(&world).await);
    let world = with_pins(world, &[&first, &second]);
    let (one, other) = tokio::join!(finish(&world, &first, None), finish(&world, &second, None));
    assert_eq!(usize::from(one.is_ok()) + usize::from(other.is_ok()), 1);
    let refused = if one.is_ok() { other } else { one };
    assert!(matches!(module_error(refused), E::DeviceLimit { .. }));
    assert_eq!(count(&world, "device WHERE state = 'trusted'"), "2");
}

// Verifies: IDN-042.
#[tokio::test]
async fn a_person_removes_only_the_own_phone_and_its_session_renews_nothing() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let request = |device| RemoveDeviceRequest { device_id: device };
    let admitted = asked::<op::RemoveDevice>(session, PARTY, &phone.phone_key);
    let unknown = DeviceId::parse("dev_01m8qedc00e008000000000009").unwrap();
    let mut context = world.context();
    let answer = world
        .sign_in
        .remove_device(&mut context, &admitted, request(unknown))
        .await;
    assert_eq!(module_error(answer), E::DeviceNotTrusted);
    let own = DeviceId::parse(DEVICE).unwrap();
    let mut context = world.context();
    let answer = world
        .sign_in
        .remove_device(&mut context, &admitted, request(own))
        .await;
    assert_eq!(answer.unwrap().device.state, IdentityDeviceState::Removed);
    assert!(renew(&world, session, &phone.phone_key).await.is_err());
    assert_eq!(active(&world), "0");
    assert_eq!(count(&world, "device_key WHERE ended_at IS NULL"), "0");
}
