// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sign-in on a trusted phone: what gets a session, and what never does.

use identity::{CompleteSignInRequest, CompleteSignInResponse, IdentityConfirmation};
use identity::{IdentityError as E, IdentitySealedPin, IdentitySignInStart, IdentityWay, op};
use kit_contract::{Base64, Halt};
use kit_ids::{DeviceId, Instant, SessionId};
use proofs::{Binding, Channel, Entry, Reference, SignedBytes, Word};

use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, hex, public, shown};

pub(crate) fn row_id(text: &str) -> String {
    let id = text.split_once('_').unwrap().1;
    let party = format!("pty_{id}");
    let bytes = kit_ids::PartyId::parse(&party).unwrap().to_bytes();
    hex(&bytes)
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut pool = 0_u32;
        for at in 0..3 {
            pool = (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0));
        }
        for at in 0..4 {
            let sign = SIGNS[usize::try_from((pool >> (18 - 6 * at)) & 63).unwrap()];
            out.push(if at <= chunk.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    out
}

pub(crate) fn unbase64(text: &str) -> Vec<u8> {
    let (mut out, mut pool, mut bits) = (Vec::new(), 0_u32, 0_u32);
    for sign in text.bytes().take_while(|b| *b != b'=') {
        let value = match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        pool = ((pool << 6) | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((pool >> bits) & 0xff).unwrap());
        }
    }
    out
}

pub(crate) struct Phone {
    pub(crate) phone_key: PhoneKey,
    pub(crate) approval_key: PhoneKey,
}

/// A trusted phone of a person, written as the module would have left it.
pub(crate) fn trusted<P: Send + Sync>(world: &World<P>) -> Phone {
    let (party, device) = (row_id(PARTY), row_id(DEVICE));
    let phone = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{party}')"
    ));
    world.write(&format!(
        "INSERT INTO identity.device (id, party_id) VALUES ('{device}', '{party}')"
    ));
    for (kind, key, proof) in [
        ("phone", &phone.phone_key, "'proof'"),
        ("approval", &phone.approval_key, "NULL"),
    ] {
        let public = hex(&key.public());
        world.write(&format!(
            "INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id,
             hardware_proof, enrolment) VALUES ('{}', decode('{public}', 'hex'), '{kind}',
             '{device}', '{party}', {proof}, 'enrolment')",
            key.thumbprint()
        ));
    }
    world.write("UPDATE identity.device_key SET guard_state = 'entered'");
    world.write(&format!(
        "UPDATE identity.device SET state = 'trusted', trusted_at = now(),
         trust_basis = '{{branch,pin}}' WHERE id = '{device}'"
    ));
    phone
}

pub(crate) async fn begin<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
) -> (SessionId, Instant) {
    let device = DeviceId::parse(DEVICE).unwrap();
    let start = IdentitySignInStart::DeviceId(device);
    let answer = world.start(start).await;
    (answer.session_id, answer.expires_at)
}

pub(crate) fn content(session: SessionId, until: Instant) -> String {
    let binding = Binding {
        reference: Reference::read(&session.to_string()).unwrap(),
        until: proofs::Instant::from_millis(u64::try_from(until.unix_millis()).unwrap()).unwrap(),
    };
    proofs::content(&Entry::SignIn, &binding, Channel::App)
        .unwrap()
        .write()
        .unwrap()
}

/// The evidence of finger or face, signed with this key.
/// The bytes behind a standard text.
pub(crate) fn bytes(text: &Base64) -> Vec<u8> {
    let (mut out, mut pool, mut bits) = (Vec::new(), 0_u32, 0_u32);
    for sign in text.as_str().bytes().take_while(|sign| *sign != b'=') {
        let value = match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        pool = ((pool & 0xff) << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((pool >> bits) & 0xff).unwrap());
        }
    }
    out
}

pub(crate) fn finger(key: &PhoneKey, session: SessionId, until: Instant) -> IdentityConfirmation {
    let (content, shown) = (content(session, until), shown());
    let signed = SignedBytes::new(&cell(), content.as_bytes(), shown.as_bytes());
    let signature: [u8; 64] = key.sign(signed.as_bytes()).try_into().unwrap();
    let mut evidence = proofs::Object::new();
    for (name, value) in [
        ("method", "signature".to_owned()),
        ("content", content),
        ("shown", shown),
        ("challenge", Word::write(&signed.challenge())),
        (
            "signature",
            Word::write(&proofs::PhoneSignature::from(signature)),
        ),
        ("key", key.thumbprint()),
        ("device", DEVICE.to_owned()),
    ] {
        evidence.put(name, proofs::Value::Text(value)).unwrap();
    }
    IdentityConfirmation::Evidence(Base64::parse(&base64(evidence.write().as_bytes())).unwrap())
}

pub(crate) async fn complete<P: pin::PinApi<Store = kit_contract::NoStore>>(
    world: &World<P>,
    session: SessionId,
    confirmation: IdentityConfirmation,
) -> Result<CompleteSignInResponse, Halt<E>> {
    let request = CompleteSignInRequest {
        session_id: session,
        confirmation: Some(confirmation),
        passkey: None,
        replaced_device_id: None,
    };
    let admitted = public::<op::CompleteSignIn>();
    world
        .sign_in
        .complete_sign_in(&mut world.context(), &admitted, request)
        .await
}

pub(crate) fn refused(answer: Result<CompleteSignInResponse, Halt<E>>, error: &E) {
    match answer {
        Err(Halt::Module(found)) => assert_eq!(found, *error),
        other => panic!("{other:?}"),
    }
}

pub(crate) fn active(world: &World) -> String {
    world
        .db
        .ask("SELECT count(*) FROM identity.session WHERE state = 'active'")
}

#[tokio::test]
async fn a_finger_signs_in_once() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    let answer = complete(&world, session, evidence.clone()).await.unwrap();
    assert_eq!(answer.session.way, Some(IdentityWay::Device));
    refused(complete(&world, session, evidence).await, &E::SignInFailed);
}

#[tokio::test]
async fn one_proof_counts_for_its_own_sign_in_only() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (first, until) = begin(&world).await;
    let (second, _) = begin(&world).await;
    let evidence = finger(&phone.approval_key, first, until);
    refused(complete(&world, second, evidence).await, &E::ProofInvalid);
    assert_eq!(active(&world), "0");
}

#[tokio::test]
async fn a_stranger_key_gets_nothing() {
    let world = World::new().await;
    trusted(&world);
    let (session, until) = begin(&world).await;
    let stranger = finger(&PhoneKey::new(), session, until);
    refused(complete(&world, session, stranger).await, &E::ProofInvalid);
}

#[tokio::test]
async fn two_at_once_with_one_proof_make_one_session() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    let (one, two) = tokio::join!(
        complete(&world, session, evidence.clone()),
        complete(&world, session, evidence)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert_eq!(active(&world), "1");
}

#[tokio::test]
async fn no_session_without_risk_or_token() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    *world.answers.risk.lock().unwrap() = None;
    let answer = complete(&world, session, evidence.clone()).await;
    // Silence is `risk.missingAnswer`, a challenge: the finger alone opens nothing.
    assert!(matches!(
        answer,
        Err(Halt::Module(E::MoreProofNeeded { .. }))
    ));
    *world.answers.risk.lock().unwrap() = Some("allow");
    *world.answers.no_token.lock().unwrap() = true;
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    let answer = complete(&world, session, evidence).await;
    assert!(matches!(answer, Err(Halt::Passed(_))));
    assert_eq!(active(&world), "0");
}

#[tokio::test]
async fn a_blocked_access_or_phone_gets_no_session() {
    let world = World::new().await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    world.write("UPDATE identity.access SET state = 'blocked', blocked_by = 'customer'");
    // The block ends the running sign-in with it.
    refused(complete(&world, session, evidence).await, &E::SignInFailed);
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    refused(complete(&world, session, evidence).await, &E::AccessBlocked);
}

// Verifies: IDN-021.
#[tokio::test]
async fn an_ended_approval_key_says_that_the_fingers_changed() {
    let world = World::new().await;
    let phone = trusted(&world);
    world.write(
        "UPDATE identity.device_key SET ended_at = now(), end_reason = 'biometrics_changed'
         WHERE kind = 'approval'",
    );
    let (session, until) = begin(&world).await;
    let evidence = finger(&phone.approval_key, session, until);
    refused(
        complete(&world, session, evidence).await,
        &E::BiometricsChanged,
    );
}

/// The PIN is not compared for somebody who does not hold the phone key.
// Verifies: IDN-031.
#[tokio::test]
async fn a_pin_without_the_phone_key_is_never_asked() {
    let world = World::new().await;
    trusted(&world);
    let (session, until) = begin(&world).await;
    let (content, shown) = (content(session, until), shown());
    let signed = SignedBytes::new(&cell(), content.as_bytes(), shown.as_bytes());
    let text = |bytes: &[u8]| Base64::parse(&base64(bytes)).unwrap();
    let sealed = IdentitySealedPin {
        envelope: text(b"envelope"),
        content: text(content.as_bytes()),
        shown: text(shown.as_bytes()),
        signature: Some(text(&PhoneKey::new().sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    };
    let sealed = IdentityConfirmation::SealedPin(sealed);
    // The fake of the PIN service has no sample, so a call to it would end otherwise.
    refused(complete(&world, session, sealed).await, &E::ProofInvalid);
}

/// The bytes of a Base64 text that the module has written.
pub(crate) fn decode(text: &str) -> Vec<u8> {
    const SIGNS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut pool, mut bits, mut out) = (0_u32, 0_u32, Vec::new());
    for sign in text.trim_end_matches('=').chars() {
        pool = ((pool << 6) | u32::try_from(SIGNS.find(sign).unwrap()).unwrap()) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((pool >> bits) & 0xff).unwrap());
        }
    }
    out
}

/// The declarations of the parts, as the program would collect them.
pub(crate) fn declaration(
    operation: &str,
    binding: &proofs::Binding,
) -> Option<(proofs::Content, identity::IdentityLevel)> {
    let level = match operation {
        "movement.Submit" | "movement.Resolve" | "agents.Submit" => {
            identity::IdentityLevel::Approve
        }
        "movement.Reverse" => identity::IdentityLevel::ApprovePlus,
        _ => return None,
    };
    let facts = proofs::PayerCode {
        purpose: Word::read("balance_print").unwrap(),
        most: proofs::Money::new(0, Word::read("ETB").unwrap()).unwrap(),
        only: None,
    };
    let content = proofs::content(&facts, binding, proofs::Channel::App).unwrap();
    Some((content, level))
}
