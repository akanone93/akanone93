// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Samples of stop orders and of the evidence that a lift can carry.

use proofs::{
    Closed as _, Hash, LiftProof, Object, PhoneSignature, Restrict, Restriction, Scope,
    SentEvidence, SentMethod, ServiceLevel, Stop, StopAction, UnprovenLift, Value,
};

use super::meaning::code;
use super::samples::Visitor;
use super::{ENDS, base64url, w};

pub const STOP_ID: &str = "stp_01jv0000000000000000000000";
pub const PERSON_SCOPE: &str = "party:pty_01jv0000000000000000000000";

pub fn stop() -> Stop {
    Stop {
        n: 41,
        action: restrict(Restriction::Stop, "cell", Some(ServiceLevel::ReadOnly)),
        reason: w("cover_missing"),
        until: None,
    }
}

pub fn restrict(restriction: Restriction, scope: &str, level: Option<ServiceLevel>) -> StopAction {
    StopAction::Restrict(Restrict {
        restriction,
        scope: w(scope),
        level,
    })
}

pub fn lift(scope: &str, level: Option<ServiceLevel>, needs: LiftProof) -> StopAction {
    StopAction::Lift(UnprovenLift {
        scope: w(scope),
        level,
        needs,
    })
}

/// A lift that the person has asked for who has asked for the stop.
pub fn own_lift(proofs: Vec<SentEvidence>) -> Stop {
    Stop {
        action: lift(PERSON_SCOPE, None, LiftProof::Person(proofs)),
        reason: w("own_stop"),
        ..stop()
    }
}

/// The two proofs of a person: with the approval key, and with PIN and phone key.
pub fn two_proofs() -> Vec<SentEvidence> {
    let evidence = |method, key: &[u8], pin_proof: Option<&str>| SentEvidence {
        method,
        content: w(r#"{"act":"change"}"#),
        shown: w(r#"{"language":"am"}"#),
        challenge: Hash::of(b"challenge"),
        signature: PhoneSignature::from([7; 64]),
        key: Hash::of(key),
        device: w("device-1"),
        pin_proof: pin_proof.map(w),
    };
    vec![
        evidence(SentMethod::Signature, b"approval key", None),
        evidence(SentMethod::Pin, b"phone key", Some("a.b.c")),
    ]
}

/// The text that one proof is, written beside the library.
pub fn evidence_text(proof: &SentEvidence) -> String {
    let mut object = Object::new();
    let mut put = |name: &str, value: String| object.put(name, Value::Text(value)).unwrap();
    put("method", code(proof.method));
    put("content", proof.content.as_str().to_owned());
    put("shown", proof.shown.as_str().to_owned());
    put("challenge", base64url(proof.challenge.as_bytes()));
    put("signature", base64url(proof.signature.as_bytes()));
    put("key", base64url(proof.key.as_bytes()));
    put("device", proof.device.as_str().to_owned());
    if let Some(pin_proof) = &proof.pin_proof {
        put("pin_proof", pin_proof.as_str().to_owned());
    }
    object.write()
}

pub fn every_stop(visitor: &mut impl Visitor) {
    for level in ServiceLevel::ALL.iter().copied() {
        let body = Stop {
            action: restrict(Restriction::Stop, "cell", Some(level)),
            ..stop()
        };
        visitor.visit(&format!("stop of the cell, {}", code(level)), STOP_ID, body);
    }
    for scope in [
        "exit:cash",
        "connector:switch-1",
        "part:engine",
        "module:cards",
        PERSON_SCOPE,
        "account:lac_01jv0000000000000000000000",
        "key:guard-7",
        "release:sha256:00",
    ] {
        let body = Stop {
            action: restrict(Restriction::Tighten, scope, None),
            until: Some(w(ENDS)),
            ..stop()
        };
        let word = scope.split(':').next().unwrap();
        visitor.visit(&format!("tighten {word}"), STOP_ID, body);
    }
    let level = Some(ServiceLevel::Normal);
    let body = Stop {
        action: lift("cell", level, LiftProof::TwoStaff),
        ..stop()
    };
    visitor.visit("lift of the cell", STOP_ID, body);
    let body = Stop {
        action: lift(PERSON_SCOPE, None, LiftProof::TwoStaff),
        reason: w("own_stop"),
        ..stop()
    };
    visitor.visit("lift of an own stop by staff", STOP_ID, body);
    visitor.visit("lift of an own stop", STOP_ID, own_lift(two_proofs()));
}

/// The scope of an order, whatever it does.
pub fn scope_of(stop: &Stop) -> &Scope {
    match &stop.action {
        StopAction::Restrict(order) => &order.scope,
        StopAction::Lift(order) => &order.scope,
    }
}
