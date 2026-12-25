// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements about a person, and the content that staff sign.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Amount, Channel, Common, Draft, Hash, Kind, PinProof, Refusal, Session, SignInWay, Software,
    StaffContent, UssdInput, Word as _,
};
use support::person::{SOFTWARE_ID, pin_proof, session, software, staff_content};
use support::{AUDIENCE, CELL, ED25519, Judged as _, MADE, P256, Register, common_of, w};

fn draft<T: Kind>(common: &Common, body: &T) -> Option<Refusal> {
    Draft::new(P256.alg, &w(P256.kid), common, body).err()
}

fn ends(common: &Common, millis: u64) -> Common {
    let end = common.iat.as_millis().checked_add(millis).unwrap();
    Common {
        exp: proofs::Instant::from_millis(end).unwrap(),
        ..common.clone()
    }
}

// Verifies: PRF-001.
#[test]
fn a_session_and_a_pin_proof_live_five_minutes() {
    let common = common_of("token-1", &session());
    assert_eq!(common.exp.since(common.iat), Some(300_000));
    for (life, refusal) in [
        (299_999, Some(Refusal::Time)),
        (300_000, None),
        (300_001, Some(Refusal::Time)),
    ] {
        assert_eq!(draft(&ends(&common, life), &session()), refusal);
        assert_eq!(draft(&ends(&common, life), &pin_proof()), refusal);
    }
}

// Verifies: PRF-001.
#[test]
fn a_session_without_key_or_sign_in_exists_on_ussd_only() {
    let refused = |body: Session| draft(&common_of("token-1", &body), &body);
    let bound_to = w("operator-session-1");
    assert_eq!(refused(session()), None);
    let keyless = Session {
        bound_to,
        ..session()
    };
    assert_eq!(keyless.key(), None);
    assert_eq!(refused(keyless.clone()), Some(Refusal::Content));
    let ussd = Session {
        channel: Channel::Ussd,
        way: SignInWay::None,
        ..keyless
    };
    assert_eq!(refused(ussd), None);
    let nobody = Session {
        way: SignInWay::None,
        ..session()
    };
    assert_eq!(refused(nobody), Some(Refusal::Content));
    let later = Session {
        at: w("2026-12-22T09:15:04.121Z"),
        ..session()
    };
    assert_eq!(refused(later), Some(Refusal::Content));
    let pin = PinProof {
        set_at: w("2026-12-22T09:15:04.121Z"),
        ..pin_proof()
    };
    assert_eq!(
        draft(&common_of("pin-1", &pin), &pin),
        Some(Refusal::Content)
    );
}

// Verifies: PRF-022.
#[test]
fn an_input_on_ussd_counts_for_its_session_and_number_or_envelope() {
    let (session, other) = (w("operator-session-1"), w("operator-session-2"));
    let (number, stranger) = (w("+251911223344"), w("+251911223345"));
    let start = UssdInput::start(w("operator-session-1"), &number);
    assert_eq!(start.proves_start(&session, &number), Ok(()));
    assert_eq!(start.proves_start(&other, &number), Err(Refusal::Differs));
    assert_eq!(
        start.proves_start(&session, &stranger),
        Err(Refusal::Differs)
    );
    let same_bytes = b"+251911223344";
    assert_eq!(
        start.proves_secret(&session, same_bytes),
        Err(Refusal::Differs)
    );
    let secret = UssdInput::secret(w("operator-session-1"), same_bytes);
    assert_eq!(secret.proves_secret(&session, same_bytes), Ok(()));
    assert_eq!(
        secret.proves_secret(&other, same_bytes),
        Err(Refusal::Differs)
    );
    assert_eq!(
        secret.proves_secret(&session, b"other"),
        Err(Refusal::Differs)
    );
    assert_eq!(
        secret.proves_start(&session, &number),
        Err(Refusal::Differs)
    );
}

// Verifies: PRF-001.
#[test]
fn software_pays_once_for_one_cell_within_a_day() {
    let right = common_of(SOFTWARE_ID, &software());
    assert_eq!(draft(&right, &software()), None);
    assert_eq!(draft(&ends(&right, 1), &software()), None);
    let late = ends(&right, 86_400_001);
    assert_eq!(draft(&late, &software()), Some(Refusal::Time));
    for aud in [vec![w(AUDIENCE)], vec![w(CELL), w(AUDIENCE)]] {
        let common = Common {
            aud,
            ..right.clone()
        };
        assert_eq!(draft(&common, &software()), Some(Refusal::Content));
    }
    for jti in [
        "key-1",
        "0198C0DE-0000-7000-8000-000000000001",
        "0198c0de000070008000000000000001",
        "0198c0de-0000-7000-8000-00000000000g",
        "0198c0de-0000-7000-8000-000000000001-",
    ] {
        let common = Common {
            jti: w(jti),
            ..right.clone()
        };
        assert_eq!(draft(&common, &software()), Some(Refusal::Content), "{jti}");
    }
    let reference = |length| proofs::CompanyReference::read(&"7".repeat(length)).is_ok();
    assert!(reference(35) && !reference(36) && !reference(0));
}

// Verifies: PRF-001. What a receiver of the type refuses although the signature fits.
#[test]
fn software_with_another_destination_or_member_is_refused() {
    let made = ED25519.make(&common_of(SOFTWARE_ID, &software()), &software());
    let payload = support::unbase64url(made.as_str().split('.').nth(1).unwrap());
    let cell = w(CELL);
    let expected = proofs::Expected {
        audience: CELL,
        ..support::expected(&cell)
    };
    let read = |payload: &str| {
        let text = ED25519.sign_raw(&ED25519.header(Software::TYP), payload);
        let text = proofs::Statement::received(text);
        let keys = ED25519.keys::<Software>();
        Software::judge(text, None, &expected, &keys, Register::First).err()
    };
    assert_eq!(read(&payload), None);
    for (one, other) in [
        ("bank:CBETETAA:1000123456789", "bank:CBETETAA:1000-1234"),
        ("bank:CBETETAA:1000123456789", "1000123456789"),
        (
            r#""to_name":"Supplier & Sons""#,
            r#""to_name":"Supplier & \u001b""#,
        ),
        (r#","to_name":"Supplier & Sons""#, ""),
        ("INV-2026/118", "INV-2026/118 INV-2026/118 INV-2026/118"),
    ] {
        let changed = payload.replace(one, other);
        assert_ne!(changed, payload);
        assert_eq!(read(&changed), Some(Refusal::Content), "{other}");
    }
}

// Verifies: PRF-008.
// Example: PRF-008/a.
#[test]
fn staff_sign_the_digest_of_the_complete_content() {
    let content = staff_content(br#"{"fee_percent":"1"}"#);
    assert_eq!(content.compare(br#"{"fee_percent":"1"}"#), Ok(()));
    assert_eq!(
        content.compare(br#"{"fee_percent":"0"}"#),
        Err(Refusal::Differs)
    );
    let text = content.write().unwrap();
    assert_eq!(StaffContent::read(text.as_bytes()).unwrap(), content);
    assert_eq!(format!("{content:?}"), "StaffContent(..)");
    let mut signed = b"wallet staff 1\0".to_vec();
    signed.extend([7; 32]);
    signed.extend(text.as_bytes());
    assert_eq!(content.challenge(&[7; 32]), Ok(Hash::of(&signed)));
    assert_ne!(content.challenge(&[8; 32]), content.challenge(&[7; 32]));
}

// Verifies: PRF-003, PRF-008.
#[test]
fn a_staff_content_in_another_form_is_refused() {
    let content = staff_content(b"{}");
    let money = StaffContent {
        amount: Some(Amount::new(5).unwrap()),
        currency: Some(w("ETB")),
        to: Some(w("lac_01jv0000000000000000000000")),
        ..content.clone()
    };
    let text = money.write().unwrap();
    assert!(StaffContent::read(text.as_bytes()).is_ok());
    for (one, other, refusal) in [
        (r#""amount":"5","#, "", Refusal::Content),
        (r#""currency":"ETB","#, "", Refusal::Content),
        (r#""kind":"config""#, r#""kind":"other""#, Refusal::Content),
        (r#""effect":"neutral","#, "", Refusal::Content),
        (r#""op":"#, r#""note":"x","op":"#, Refusal::Content),
        (":", ": ", Refusal::Form),
        ("2026-12-23", "2026-12-21", Refusal::Time),
    ] {
        let changed = text.replacen(one, other, 1);
        assert_ne!(changed, text);
        assert_eq!(
            StaffContent::read(changed.as_bytes()).err(),
            Some(refusal),
            "{other}"
        );
    }
    let nowhere = StaffContent {
        to: Some(w("lac_01jv0000000000000000000000")),
        ..content.clone()
    };
    assert_eq!(nowhere.write().err(), Some(Refusal::Content));
    let never = StaffContent {
        expires: w(MADE),
        ..content.clone()
    };
    assert_eq!(never.write().err(), Some(Refusal::Time));
    let long = StaffContent {
        op: w(&"x".repeat(8192)),
        ..content
    };
    assert_eq!(long.write().err(), Some(Refusal::Size));
}
