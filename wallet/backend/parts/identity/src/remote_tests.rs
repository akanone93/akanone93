// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the calls of `identity` take for an answer, and what they send.

#![allow(clippy::unwrap_used, reason = "a failed step stops the test")]

use super::*;

fn pin(body: &str) -> Option<PinError> {
    match refused(body.as_bytes()) {
        Failed::Refused(error) => Some(error),
        _ => None,
    }
}

// Verifies: IDN-115, ARC-031.
#[test]
fn only_a_named_refusal_of_the_pin_service_is_taken() {
    let wrong = r#"{"message":"WLT-1358 PIN_WRONG","attemptsLeft":2}"#;
    assert!(matches!(
        pin(wrong),
        Some(PinError::Wrong { attempts_left: 2 })
    ));
    let wait = r#"{"message":"WLT-1352 PIN_WAIT","retryAfterSeconds":30}"#;
    let after = Duration::from_secs(30);
    assert!(matches!(pin(wait), Some(PinError::Wait { after: a }) if a == after));
    // Without its number, unknown or unreadable: a stop, never another word.
    for body in [
        r#"{"message":"WLT-1358 PIN_WRONG"}"#,
        r#"{"message":"WLT-9999 X"}"#,
        "x",
    ] {
        assert!(pin(body).is_none(), "{body}");
    }
}

// Verifies: IDN-115, GRD-042.
#[test]
fn only_the_named_refusal_of_an_enrolment_is_a_no() {
    let said = |status, body: &str| {
        let body = body.as_bytes().to_vec();
        entered(&Answer { status, body })
    };
    let refused = r#"{"message":"WLT-2662 ENROLMENT_INVALID"}"#;
    assert_eq!(said(200, "{}"), Some(true));
    assert_eq!(said(400, refused), Some(false));
    for (status, body) in [
        (503, r#"{"message":"WLT-2664 GUARD_UNAVAILABLE"}"#),
        (403, r#"{"message":"WLT-0005"}"#),
        (500, refused),
        (400, r#"{"message":"WLT-2658 X"}"#),
        (400, "x"),
    ] {
        assert_eq!(said(status, body), None, "{status} {body}");
    }
}

// Verifies: GRD-042.
#[test]
fn an_enrolment_is_sent_with_the_members_of_the_guard_request() {
    let text = |value: &str| Base64::parse(value).unwrap();
    let party = PartyId::parse("pty_01jv000000e00800000000000a").unwrap();
    let enrolment = KeyEnrolment {
        phone_key: text("cGhvbmU="),
        approval_key: Some(text("YXBw")),
        content: PersonalText::new("content".to_owned()),
        shown: text("c2hvd24="),
        challenge: text("Y2hhbA=="),
        signature: text("c2ln"),
        key: "thumbprint".to_owned(),
        device: "device".to_owned(),
        pin_proof: Some(text("cHJvb2Y=")),
    };
    let expected = json!({
        "partyId": "pty_01jv000000e00800000000000a",
        "keys": [
            { "kind": "GUARD_KEY_KIND_PHONE", "publicKey": "cGhvbmU=" },
            { "kind": "GUARD_KEY_KIND_APPROVAL", "publicKey": "YXBw" },
        ],
        "enrolment": {
            "method": "GUARD_CONFIRMATION_METHOD_PIN",
            "content": "content",
            "shown": "c2hvd24=",
            "challenge": "Y2hhbA==",
            "signature": "c2ln",
            "key": "thumbprint",
            "device": "device",
            "pinProof": "cHJvb2Y=",
        },
    });
    assert_eq!(register_body(party, &enrolment), expected);
}
