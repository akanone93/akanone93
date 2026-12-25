// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements that no receiver accepts, most of them with a signature that fits, and the borders
//! of what is accepted. Every line is one change away from a right one.

use proofs::{
    Common, Connector, Cover, Env, Gate, Instruction, Kind, Permit, PinProof, Stop, Word as _,
};

use super::cases::Case;
use super::meaning::Meaning as _;
use super::samples::{PERMIT_ID, permit};
use super::wrong_bodies::wrong_bodies;
use super::wrong_persons::wrong_persons;
use super::{
    AUDIENCE, CELL, ED25519, ENDS, ISSUER, OTHER_CELL, OTHER_P256, P256, STRANGER, base64url,
    common, unbase64url, w, with_s,
};

pub fn wrong_cases() -> Vec<Case> {
    let mut all = receivers();
    all.extend(times());
    all.extend(environments());
    all.extend(headers());
    all.extend(signatures());
    all.extend(second_signatures());
    all.extend(wrong_bodies());
    all.extend(wrong_persons());
    all.extend(limits());
    all
}

/// A right permit as text and as a good line that a receiver sees in another way.
fn right_permit() -> (String, Vec<String>) {
    let common = common(PERMIT_ID);
    let mut values = common.meaning();
    values.extend(permit().meaning());
    let text = ED25519.make(&common, &permit()).as_str().to_owned();
    (text, values)
}

fn permit_line(name: &str, expect: &str, changed: &[(&str, &str)]) -> Case {
    let (text, values) = right_permit();
    let case = Case::new((name, Permit::TYP, expect), &text, &ED25519, changed);
    if expect == "ok" {
        case.saying(values)
    } else {
        case
    }
}

fn receivers() -> Vec<Case> {
    let (alg, public) = (P256.alg.write(), P256.kid);
    let shorter = AUDIENCE.strip_suffix("engine").unwrap();
    let longer = format!("{AUDIENCE}-2");
    [
        (
            "another type is expected",
            "type",
            ("typ", Instruction::TYP),
        ),
        ("another issuer is expected", "issuer", ("issuer", AUDIENCE)),
        (
            "the key is not known",
            "key",
            ("key_kid", "test-only-other"),
        ),
        (
            "the key belongs to another part",
            "key",
            ("key_iss", AUDIENCE),
        ),
        (
            "the receiver is not named",
            "audience",
            ("audience", ISSUER),
        ),
        (
            "the receiver is the start of a named one",
            "audience",
            ("audience", shorter),
        ),
        (
            "the receiver begins like a named one",
            "audience",
            ("audience", &longer),
        ),
        (
            "the receiver belongs to another cell",
            "cell",
            ("cell", OTHER_CELL),
        ),
        ("the receiver is in test", "environment", ("env", "test")),
        (
            "the same bytes came before",
            "repeated",
            ("register", "same_bytes"),
        ),
        (
            "other bytes came before with this jti",
            "conflict",
            ("register", "other_bytes"),
        ),
        (
            "the register does not answer",
            "unsure",
            ("register", "no_answer"),
        ),
    ]
    .map(|(name, expect, change)| permit_line(name, expect, &[change]))
    .into_iter()
    .chain([permit_line(
        "the key has another method",
        "key",
        &[("key_alg", &alg), ("key_public_of", public)],
    )])
    .collect()
}

fn times() -> Vec<Case> {
    let second = "2026-12-22T09:15:03.120Z";
    let more = "2026-12-22T09:15:03.119Z";
    vec![
        permit_line(
            "before its start",
            "time",
            &[("now", "2026-12-22T09:15:04.119Z")],
        ),
        permit_line(
            "ahead by exactly the tolerance",
            "ok",
            &[("now", second), ("tolerance_ms", "1000")],
        ),
        permit_line(
            "ahead by a millisecond more than the tolerance",
            "time",
            &[("now", more), ("tolerance_ms", "1000")],
        ),
        permit_line(
            "at its end with a tolerance",
            "time",
            &[("now", ENDS), ("tolerance_ms", "5000")],
        ),
        permit_line("last moment", "ok", &[("now", "2026-12-23T09:15:04.119Z")]),
        permit_line("at its end", "time", &[("now", ENDS)]),
    ]
}

/// Statement and key name a cell and an environment of their own. The issuer has no name of a
/// part here, so that the registration of the key says nothing about it.
fn environments() -> Vec<Case> {
    let nobody = "technical-user-1";
    let made = |cell: &str, env| {
        let common = Common {
            iss: w(nobody),
            cell: w(cell),
            env,
            ..common(PERMIT_ID)
        };
        let made = ED25519.make(&common, &permit());
        let mut values = common.meaning();
        values.extend(permit().meaning());
        (made.as_str().to_owned(), values)
    };
    let line = |name, expect, (text, values): (String, Vec<String>), changed: &[(&str, &str)]| {
        let mut all = vec![("issuer", nobody), ("key_iss", nobody)];
        all.extend(changed);
        let case = Case::new((name, Permit::TYP, expect), &text, &ED25519, &all);
        if expect == "ok" {
            case.saying(values)
        } else {
            case
        }
    };
    let own = || made(CELL, Env::Live);
    let test = [("env", "test"), ("key_env", "test")];
    vec![
        line(
            "a statement for another cell under a key of this cell",
            "cell",
            made(OTHER_CELL, Env::Live),
            &[],
        ),
        line(
            "the key belongs to another cell",
            "cell",
            own(),
            &[("key_cell", OTHER_CELL)],
        ),
        line(
            "a statement of the test under a key of this environment",
            "environment",
            made(CELL, Env::Test),
            &[],
        ),
        line(
            "the key belongs to the test",
            "environment",
            own(),
            &[("key_env", "test")],
        ),
        line(
            "everything belongs to the test",
            "ok",
            made(CELL, Env::Test),
            &test,
        ),
    ]
}

fn headers() -> Vec<Case> {
    let header = ED25519.header(Permit::TYP);
    let payload = payload_of(&right_permit().0);
    [
        ("no method", "form", "EdDSA", "none"),
        ("another method in the header", "key", "EdDSA", "ES256"),
        (
            "a further member in the header",
            "form",
            r#""kid""#,
            r#""jku":"x","kid""#,
        ),
        (
            "another type in the header",
            "type",
            Permit::TYP,
            Instruction::TYP,
        ),
        ("a general type in the header", "type", Permit::TYP, "JWT"),
    ]
    .map(|(name, expect, from, to)| {
        let text = ED25519.sign_raw(&header.replace(from, to), &payload);
        Case::new((name, Permit::TYP, expect), &text, &ED25519, &[])
    })
    .into()
}

/// The two numbers of a signature in the form that certificates use.
fn der(signature: &[u8; 64]) -> Vec<u8> {
    let number = |digits: &[u8]| {
        let mut digits: Vec<u8> = digits
            .iter()
            .copied()
            .skip_while(|digit| *digit == 0)
            .collect();
        if digits[0] >= 0x80 {
            digits.insert(0, 0);
        }
        [vec![2, u8::try_from(digits.len()).unwrap()], digits].concat()
    };
    let inside = [number(&signature[..32]), number(&signature[32..])].concat();
    [vec![0x30, u8::try_from(inside.len()).unwrap()], inside].concat()
}

fn signatures() -> Vec<Case> {
    let made = P256.make(&common(PERMIT_ID), &permit());
    let text = made.as_str().to_owned();
    let (signed, letters) = text.rsplit_once('.').unwrap();
    let low = with_s(P256.sign(signed.as_bytes()), false);
    let high = with_s(low, true);
    let (longer, shorter) = ([low.as_slice(), &[0]].concat(), &low[..63]);
    let foreign = STRANGER.sign(signed.as_bytes());
    let payload = payload_of(&text);
    let raised = base64url(payload.replace("50000", "50001").as_bytes());
    let changed = format!("{}.{raised}.{letters}", signed.split('.').next().unwrap());
    let last = |other: char| format!("{}{other}", &text[..text.len() - 1]);
    let unused = ['B', 'R', 'h', 'x'].map(last);
    let mut all: Vec<Case> = [
        (
            "a signature with a high s",
            "signature",
            with(signed, &high),
        ),
        (
            "a signature in the form of a certificate",
            "form",
            with(signed, &der(&low)),
        ),
        (
            "a signature with a byte more",
            "form",
            with(signed, &longer),
        ),
        (
            "a signature with a byte less",
            "form",
            with(signed, shorter),
        ),
        (
            "signature of another key",
            "signature",
            with(signed, &foreign),
        ),
        ("signature of zeros", "signature", with(signed, &[0; 64])),
        ("unused bits in the last letter", "form", unused[0].clone()),
        ("amount changed after the signature", "signature", changed),
        ("signature missing", "form", signed.to_owned()),
        ("a part too many", "form", format!("{text}.AAAA")),
        ("padding", "form", format!("{text}==")),
    ]
    .map(|(name, expect, text)| Case::new((name, Permit::TYP, expect), &text, &P256, &[]))
    .into();
    let (text, _) = right_permit();
    let (signed, _) = text.rsplit_once('.').unwrap();
    let zero = with(signed, &[0; 64]);
    let name = ("an Ed25519 signature of zeros", Permit::TYP, "signature");
    all.push(Case::new(name, &zero, &ED25519, &[]));
    all
}

fn with(signed: &str, signature: &[u8]) -> String {
    format!("{signed}.{}", base64url(signature))
}

/// A permit with a second signature. The type needs none, but a receiver can ask for one.
fn second_signatures() -> Vec<Case> {
    let (text, values) = right_permit();
    let first = |name, expect| Case::new((name, Permit::TYP, expect), &text, &ED25519, &[]);
    let made = |common: &Common| P256.make(common, &permit()).as_str().to_owned();
    let right = made(&common(PERMIT_ID));
    let (signed, _) = right.rsplit_once('.').unwrap();
    let forged = with(signed, &with_s(OTHER_P256.sign(signed.as_bytes()), false));
    let payload = payload_of(&text);
    let raw = |typ, payload: &str| P256.sign_raw(&P256.header(typ), payload);
    let other = Common {
        jti: w("prm_01jv0000000000000000000001"),
        ..common(PERMIT_ID)
    };
    let long = "A".repeat(8193);
    let second = |name, expect, text: &str| first(name, expect).with_second(text, &P256);
    vec![
        second("a second signature by another method", "ok", &right).saying(values),
        second(
            "a second signature of another type",
            "type",
            &raw(Instruction::TYP, &payload),
        ),
        second("a second signature that does not fit", "signature", &forged),
        second(
            "a second signature over another payload",
            "content",
            &made(&other),
        ),
        second("a second statement that is too long", "size", &long),
        second("a second text without form", "form", &long[1..]),
        first("the first signature again as the second", "repeated").with_second(&text, &ED25519),
        second_of_another_cell(),
    ]
}

/// The issuer is no part of a cell, so that only the registered keys say where it belongs.
fn second_of_another_cell() -> Case {
    let nobody = "technical-user-1";
    let common = Common {
        iss: w(nobody),
        ..common(PERMIT_ID)
    };
    let made = |key: &super::TestKey| key.make(&common, &permit()).as_str().to_owned();
    let changed = [("issuer", nobody), ("key_iss", nobody)];
    let name = "a second signature under a key of another cell";
    Case::new(
        (name, Permit::TYP, "cell"),
        &made(&ED25519),
        &ED25519,
        &changed,
    )
    .with_second(&made(&P256), &P256)
    .with_second_cell(OTHER_CELL)
}

pub fn payload_of(text: &str) -> String {
    unbase64url(text.split('.').nth(1).unwrap())
}

/// A permit whose compact form has this length.
fn permit_of(length: usize) -> String {
    let mut body = permit();
    let short = ED25519.make(&common(PERMIT_ID), &body).as_str().len();
    let more = (length - short) * 3 / 4;
    (more - 3..more + 3)
        .map(|more| {
            body.request_key = w(&"k".repeat(5 + more));
            let mut object =
                proofs::Object::read(payload_of(&right_permit().0).as_bytes(), 8192).unwrap();
            object.take("request_key");
            let long = proofs::Value::Text("k".repeat(5 + more));
            object.put("request_key", long).unwrap();
            ED25519.sign_raw(&ED25519.header(Permit::TYP), &object.write())
        })
        .find(|text| text.len() == length)
        .expect("a permit of this length")
}

fn limits() -> Vec<Case> {
    let longest = permit_of(8192);
    let payload = payload_of(&longest);
    let mut body = permit();
    let start = payload.find("kkk").unwrap();
    let end = payload.rfind("kkk").unwrap();
    body.request_key = w(&payload[start..end + 3]);
    let mut values = common(PERMIT_ID).meaning();
    values.extend(body.meaning());
    let mega = 1024 * 1024;
    vec![
        Case::new(
            ("a permit of 8,192 bytes", Permit::TYP, "ok"),
            &longest,
            &ED25519,
            &[],
        )
        .saying(values),
        Case::new(
            ("a permit of 8,194 bytes", Permit::TYP, "size"),
            &permit_of(8194),
            &ED25519,
            &[],
        ),
        Case::filled(("8,192 letters that are no gate", Gate::TYP, "form"), 8192),
        Case::filled(("8,193 letters that are no gate", Gate::TYP, "size"), 8193),
        Case::filled(
            (
                "8,193 letters that are no name check",
                Connector::TYP,
                "size",
            ),
            8193,
        ),
        Case::filled(("8,193 letters that are no stop", Stop::TYP, "size"), 8193),
        Case::filled(
            ("8,193 letters that are no PIN proof", PinProof::TYP, "size"),
            8193,
        ),
        Case::filled(
            ("1,048,576 letters that are no cover", Cover::TYP, "form"),
            mega,
        ),
        Case::filled(
            ("1,048,577 letters that are no cover", Cover::TYP, "size"),
            mega + 1,
        ),
    ]
}
