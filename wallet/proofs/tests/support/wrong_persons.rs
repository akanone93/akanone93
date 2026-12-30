// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements about persons and their keys whose signature fits and whose content does not.

use proofs::{Hash, Kind, Session, Software, StaffKeys, UssdInput, Value};

use super::cases::Case;
use super::meaning::Meaning as _;
use super::person::{SOFTWARE_ID, pin_proof, session, software};
use super::staff_keys::{LIST_ID, staff_keys};
use super::wrong_bodies::Changes;
use super::{
    AUDIENCE, CELL, ED25519, ENDS, OTHER_P256, P256, TestKey, base64url, common_of, unhex, w,
};

pub fn wrong_persons() -> Vec<Case> {
    let mut all = persons();
    all.extend(lists_of_keys());
    all
}

/// The end of a statement that lives five minutes.
const FIVE_MINUTES: &str = "09:20:04.120Z";

fn persons() -> Vec<Case> {
    let again = ED25519.make(&common_of("token-1", &session()), &session());
    let mut values = common_of("token-1", &session()).meaning();
    values.extend(session().meaning());
    let shown = ("a token of a session shown again", Session::TYP, "ok");
    let mut all = vec![
        Case::new(
            shown,
            again.as_str(),
            &ED25519,
            &[("register", "same_bytes")],
        )
        .saying(values),
    ];
    all.extend(
        Changes::of("token-1", &session())
            .change(
                "a session of six minutes",
                "time",
                FIVE_MINUTES,
                "09:21:04.120Z",
            )
            .change(
                "a session in the app without a sign-in",
                "content",
                "device",
                "none",
            )
            .change(
                "a session of an unknown channel",
                "content",
                r#""app""#,
                r#""web""#,
            )
            .change(
                "a session in the role of staff",
                "content",
                "customer",
                "staff",
            )
            .change(
                "a session in the app without a key",
                "content",
                r#""cnf":""#,
                r#""cnf":"x"#,
            )
            .change("a session for a staff person", "content", "pty_", "stf_")
            .cases,
    );
    all.extend(
        Changes::of("pin-1", &pin_proof())
            .change(
                "a PIN proof of six minutes",
                "time",
                FIVE_MINUTES,
                "09:21:04.120Z",
            )
            .change(
                "a PIN proof for an unknown purpose",
                "content",
                "approve",
                "pay",
            )
            .change(
                "a PIN that is set in the future",
                "content",
                "2026-10-01",
                "2026-12-24",
            )
            .cases,
    );
    let start = UssdInput::start(w("operator-session-1"), &w("+251911223344"));
    let input = Changes::of("input-1", &start);
    all.extend(
        input
            .change("an unknown input on USSD", "content", "start", "end")
            .cases,
    );
    all.extend(orders_of_software());
    all
}

fn orders_of_software() -> Vec<Case> {
    let one = format!(r#"["{CELL}"]"#);
    let two = format!(r#"["{CELL}","{AUDIENCE}"]"#);
    let mut all = Changes::of(SOFTWARE_ID, &software())
        .change("software for a second audience", "content", &one, &two)
        .change(
            "software with a jti that is no UUID",
            "content",
            SOFTWARE_ID,
            "payment-1",
        )
        .change(
            "software with a destination without a form",
            "content",
            "bank:CBETETAA:",
            "",
        )
        .change(
            "software with a hyphen in a number",
            "content",
            "1000123456789",
            "1000-123456789",
        )
        .change(
            "software that pays after more than a day",
            "time",
            ENDS,
            "2026-12-23T09:15:04.121Z",
        )
        .cases;
    let by_other_key = P256.make(&common_of(SOFTWARE_ID, &software()), &software());
    let name = (
        "software signed with the key of its requests",
        Software::TYP,
        "key",
    );
    all.push(Case::new(
        name,
        by_other_key.as_str(),
        &P256,
        &[
            ("audience", CELL),
            ("key_alg", "EdDSA"),
            ("key_kid", ED25519.kid),
            ("key_public_of", ED25519.kid),
        ],
    ));
    all
}

/// Lists of staff keys. Both custodians have signed each of them unless the name says otherwise.
fn lists_of_keys() -> Vec<Case> {
    let changes = Changes::of(LIST_ID, &staff_keys());
    let right = &changes.payload;
    let point = |key: &TestKey| base64url(&unhex(key.public));
    let (one, other) = (point(&P256), point(&OTHER_P256));
    let mut crooked = unhex(P256.public);
    crooked[64] ^= 1;
    let before = format!(
        r#""before":"{}","cell""#,
        base64url(Hash::of(b"none").as_bytes())
    );
    let signed_by_both = |name, expect, payload: &str| {
        let second = P256.sign_raw(&P256.header(StaffKeys::TYP), payload);
        changes
            .line(name, expect, payload, &ED25519)
            .with_second(&second, &P256)
    };
    let mut all: Vec<Case> = [
        ("a list with an ID of another kind", "skl_", "stp_"),
        ("a first list that follows another", r#""cell""#, &before),
        (
            "a second list without the one before",
            r#""n":"1""#,
            r#""n":"2""#,
        ),
        ("a list with the number zero", r#""n":"1""#, r#""n":"0""#),
        (
            "a list with one key for two persons",
            other.as_str(),
            one.as_str(),
        ),
        (
            "a list with one security key twice",
            "Y3JlZGVudGlhbCAx",
            "Y3JlZGVudGlhbCAw",
        ),
        (
            "a list with a point beside the curve",
            one.as_str(),
            &base64url(&crooked),
        ),
        (
            "a list with a last day before the first",
            "2027-12-22",
            "2025-12-22",
        ),
        ("a list with a key without its last day", ";2027-12-22", ""),
    ]
    .map(|(name, from, to)| {
        let payload = right.replacen(from, to, 1);
        assert_ne!(payload, *right, "{name}");
        signed_by_both(name, "content", &payload)
    })
    .into();
    let first = changes.line(
        "a list that one custodian has signed twice",
        "repeated",
        right,
        &ED25519,
    );
    let text = ED25519.sign_raw(&ED25519.header(StaffKeys::TYP), right);
    all.push(first.with_second(&text, &ED25519));
    let first = changes.line(
        "a list whose custodians have signed two lists",
        "content",
        right,
        &ED25519,
    );
    let longer = right.replacen("2027-12-22", "2027-12-23", 1);
    let text = P256.sign_raw(&P256.header(StaffKeys::TYP), &longer);
    all.push(first.with_second(&text, &P256));
    let mut again = signed_by_both("a list that was taken before", "repeated", right).row();
    again.take("register");
    again
        .put("register", Value::Text("same_bytes".into()))
        .unwrap();
    all.push(Case::from_row(again));
    all
}
