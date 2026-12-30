// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sign-in with the PIN: the PIN service is asked, and its proof is checked here.

use identity::{IdentityConfirmation, IdentityError as E, IdentitySealedPin, IdentityWay};
use kit_contract::{Base64, Halt};
use kit_ids::{Instant, SessionId};
use pin_fake::PinFake;
use proofs::{Algorithm, Common, Draft, Env, Keys, PinChannel, PinProof, PinPurpose, PinWay};
use proofs::{SignedBytes, Word};

use crate::phone::{Phone, active, base64, begin, complete, content, refused, trusted};
use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, shown};

pub(crate) const ENVELOPE: &[u8] = b"envelope";

/// The key of the PIN service and what receivers know of it.
pub(crate) fn pin_service() -> (PhoneKey, Keys) {
    let key = PhoneKey::new();
    let known = proofs::Key::new::<PinProof>(
        Word::read("pin-1").unwrap(),
        Algorithm::Es256,
        Word::read("pin").unwrap(),
        cell(),
        Env::Test,
        &key.public(),
    )
    .unwrap();
    (key, Keys::new(vec![known]).unwrap())
}

/// The statement of the PIN service over exactly these signed bytes.
fn pin_proof(key: &PhoneKey, signed: &SignedBytes, now: Instant) -> String {
    let millis = u64::try_from(now.unix_millis()).unwrap();
    let at = |millis| proofs::Instant::from_millis(millis).unwrap();
    let common = Common {
        iss: Word::read("pin").unwrap(),
        aud: vec![Word::read("identity").unwrap()],
        cell: cell(),
        env: Env::Test,
        iat: at(millis),
        exp: at(millis + 300_000),
        jti: Word::read("proof-1").unwrap(),
    };
    let body = PinProof {
        subject: Word::read(PARTY).unwrap(),
        purpose: PinPurpose::SignIn,
        signed_hash: signed.hash(),
        channel: PinChannel::App,
        device: Word::read(DEVICE).unwrap(),
        set_at: at(millis - 1_000),
        set_by: PinWay::First,
    };
    let draft = Draft::new(
        Algorithm::Es256,
        &Word::read("pin-1").unwrap(),
        &common,
        &body,
    )
    .unwrap();
    let signature = key.sign(draft.bytes());
    draft.sign(&signature).unwrap().as_str().to_owned()
}

pub(crate) fn text(bytes: &[u8]) -> Base64 {
    Base64::parse(&base64(bytes)).unwrap()
}

/// The sealed PIN of a sign-in, signed with the phone key.
pub(crate) fn sealed(
    phone_key: &PhoneKey,
    session: SessionId,
    until: Instant,
) -> IdentityConfirmation {
    let (content, shown) = (content(session, until), shown());
    let signed = SignedBytes::new(&cell(), content.as_bytes(), shown.as_bytes());
    IdentityConfirmation::SealedPin(IdentitySealedPin {
        envelope: text(ENVELOPE),
        content: text(content.as_bytes()),
        shown: text(shown.as_bytes()),
        signature: Some(text(&phone_key.sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    })
}

/// A script of the PIN service that answers this one request with a proof.
pub(crate) fn script(
    phone: &Phone,
    service: &PhoneKey,
    (session, until): (SessionId, Instant),
    now: Instant,
) -> String {
    let (content, shown) = (content(session, until), shown());
    let signed = SignedBytes::new(&cell(), content.as_bytes(), shown.as_bytes());
    let proof = base64(pin_proof(service, &signed, now).as_bytes());
    format!(
        r#"[{{ "name": "right", "operation": "CheckPin", "caller": "system",
        "request": {{"partyId": "{PARTY}", "purpose": "PIN_PURPOSE_SIGN_IN",
        "maker": {{"phone": {{"deviceId": "{DEVICE}", "phoneKey": "{}"}}}},
        "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}}}},
        "answer": {{"pinProof": "{proof}"}}, "varies": ["pinProof"] }}]"#,
        phone.phone_key.thumbprint(),
        base64(ENVELOPE),
        base64(content.as_bytes()),
        base64(shown.as_bytes()),
    )
}

// Verifies: IDN-031.
#[tokio::test]
async fn the_right_pin_on_a_known_phone_signs_in() {
    let (service, keys) = pin_service();
    let empty = World::new().await;
    let phone = trusted(&empty);
    let (session, until) = begin(&empty).await;
    let script = script(&phone, &service, (session, until), empty.now());
    // The same database, now with the PIN service that knows this request.
    let world = empty.again(PinFake::new(&script).unwrap(), keys);
    let confirmation = sealed(&phone.phone_key, session, until);
    let answer = complete(&world, session, confirmation).await.unwrap();
    assert_eq!(answer.session.way, Some(IdentityWay::Pin));
    assert_eq!(active(&world), "1");
}

#[tokio::test]
async fn a_proof_of_another_signer_gets_no_session() {
    let (_, keys) = pin_service();
    let empty = World::new().await;
    let phone = trusted(&empty);
    let (session, until) = begin(&empty).await;
    let script = script(&phone, &PhoneKey::new(), (session, until), empty.now());
    let world = empty.again(PinFake::new(&script).unwrap(), keys);
    let confirmation = sealed(&phone.phone_key, session, until);
    let answer = complete(&world, session, confirmation).await;
    refused(answer, &E::ProofInvalid);
    assert_eq!(active(&world), "0");
}

#[tokio::test]
async fn a_refusal_of_the_pin_service_gets_no_session() {
    let world = World::with(
        PinFake::samples("the PIN is wrong").unwrap(),
        Keys::new(Vec::new()).unwrap(),
    )
    .await;
    let phone = trusted(&world);
    let (session, until) = begin(&world).await;
    let confirmation = sealed(&phone.phone_key, session, until);
    let answer = complete(&world, session, confirmation).await;
    assert!(!matches!(
        answer,
        Ok(_) | Err(Halt::Module(E::DeviceNotTrusted))
    ));
    assert_eq!(active(&world), "0");
}
