// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the files in `vectors/`. The tests of `vectors.rs` read them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Instruction, Kind, Object, Permit, PinProof, Session, Software, Statement, Unchecked,
    UssdInput, Word as _,
};
use support::files::{key_row, parts, row, write};
use support::person::{SOFTWARE_ID, pin_proof, session, software};
use support::{
    AUDIENCE, CELL, ED25519, ENDS, ISSUER, MADE, OTHER_CELL, OTHER_P256, P256, PERMIT_ID, STRANGER,
    TAP, TestKey, Visitor, audience_of, base64url, common, common_of, every_type, permit,
    unbase64url, w,
};

const CANONICAL: &[(&str, &str, &str)] = &[
    ("no member", "ok", "{}"),
    ("one text", "ok", r#"{"a":"b"}"#),
    ("a list", "ok", r#"{"a":["b","c"]}"#),
    (
        "a list keeps its order and may repeat",
        "ok",
        r#"{"a":["c","b","b"]}"#,
    ),
    (
        "sorted by bytes",
        "ok",
        "{\"B\":\"1\",\"a\":\"1\",\"aa\":\"1\",\"\u{e9}\":\"1\",\"\u{ff5e}\":\"1\",\"\u{1f600}\":\"1\"}",
    ),
    (
        "escapes that are needed",
        "ok",
        r#"{"a":"\"\\\b\t\n\f\r\u0000\u001f"}"#,
    ),
    (
        "characters that need no escape",
        "ok",
        "{\"a\":\"/\u{7f}\u{e9}\u{2028}\u{1f600}\"}",
    ),
    (
        "two spellings of one letter stay two texts",
        "ok",
        "{\"a\":\"\u{e9} e\u{301}\"}",
    ),
    ("other order", "form", r#"{"b":"1","a":"1"}"#),
    (
        "sorted by UTF-16",
        "form",
        "{\"\u{1f600}\":\"1\",\"\u{ff5e}\":\"1\"}",
    ),
    ("member twice", "form", r#"{"a":"1","a":"1"}"#),
    (
        "member twice with another value",
        "form",
        r#"{"a":"1","a":"2"}"#,
    ),
    ("space before a value", "form", r#"{"a": "b"}"#),
    ("space at the start", "form", r#" {"a":"b"}"#),
    ("line feed at the end", "form", "{\"a\":\"b\"}\n"),
    ("byte order mark", "form", "\u{feff}{\"a\":\"b\"}"),
    ("text after the end", "form", r#"{"a":"b"}{}"#),
    ("comma at the end", "form", r#"{"a":"b",}"#),
    ("comma at the end of a list", "form", r#"{"a":["b",]}"#),
    ("not finished", "form", r#"{"a":"b""#),
    ("text not finished", "form", r#"{"a":"b"#),
    ("escape not finished", "form", r#"{"a":"\u00"#),
    ("empty text", "form", r#"{"a":""}"#),
    ("empty list", "form", r#"{"a":[]}"#),
    ("empty text in a list", "form", r#"{"a":["b",""]}"#),
    ("empty name", "form", r#"{"":"b"}"#),
    ("number", "form", r#"{"a":1}"#),
    ("true", "form", r#"{"a":true}"#),
    ("null", "form", r#"{"a":null}"#),
    ("object in an object", "form", r#"{"a":{"b":"c"}}"#),
    ("list in a list", "form", r#"{"a":[["b"]]}"#),
    ("object in a list", "form", r#"{"a":[{"b":"c"}]}"#),
    ("a list outside", "form", r#"["a"]"#),
    ("a text outside", "form", r#""a""#),
    ("escape of an ordinary letter", "form", r#"{"a":"\u0062"}"#),
    ("escape of a slash", "form", r#"{"a":"\/"}"#),
    (
        "long escape where a short one exists",
        "form",
        r#"{"a":"\u000a"}"#,
    ),
    ("capital letter in an escape", "form", r#"{"a":"\u001F"}"#),
    ("sign in an escape", "form", r#"{"a":"\u+01f"}"#),
    ("half of a pair", "form", r#"{"a":"\ud83d"}"#),
    ("pair as escapes", "form", r#"{"a":"\ud83d\ude00"}"#),
    ("control character without escape", "form", "{\"a\":\"\t\"}"),
    ("single quotes", "form", "{'a':'b'}"),
    ("comment", "form", r#"{"a":"b"/**/}"#),
];

fn canonical_rows() -> Vec<Object> {
    let texts = CANONICAL
        .iter()
        .map(|(name, expect, text)| row(&[("expect", expect), ("name", name), ("text", text)]));
    let long = |length: usize| format!(r#"{{"a":"{}"}}"#, "b".repeat(length));
    let sizes = [
        row(&[
            ("expect", "ok"),
            ("name", "256 bytes, the limit of this test"),
            ("text", &long(248)),
        ]),
        row(&[
            ("expect", "size"),
            ("name", "257 bytes"),
            ("text", &long(249)),
        ]),
    ];
    let bytes = [
        ("not UTF-8", "7b2261223a22ff227d"),
        ("UTF-8 longer than needed", "7b2261223a22c0af227d"),
        ("surrogate in UTF-8", "7b2261223a22eda080227d"),
    ]
    .map(|(name, digits)| row(&[("expect", "form"), ("hex", digits), ("name", name)]));
    texts.chain(sizes).chain(bytes).collect()
}

/// Collects the lines of `statements.json`.
#[derive(Default)]
struct Rows(Vec<Object>);

impl Rows {
    /// A line for a receiver that expects everything as in `common`, with some members changed.
    fn add(
        &mut self,
        name: &str,
        typ: &str,
        expect: &str,
        text: &str,
        key: &TestKey,
        changed: &[(&str, &str)],
    ) {
        let alg = key.alg.write();
        let usual = [
            ("audience", AUDIENCE),
            ("cell", CELL),
            ("env", "live"),
            ("expect", expect),
            ("issuer", ISSUER),
            ("key_alg", &alg),
            ("key_cell", CELL),
            ("key_iss", ISSUER),
            ("key_kid", key.kid),
            ("key_public_of", key.kid),
            ("name", name),
            ("now", MADE),
            ("register", "first"),
            ("tolerance_ms", "0"),
            ("typ", typ),
        ]
        .map(|(member, value)| {
            let other = changed.iter().find(|(name, _)| *name == member);
            (member, other.map_or(value, |(_, other)| *other))
        });
        let mut row = row(&usual);
        row.put("parts", parts(text)).unwrap();
        self.0.push(row);
    }
}

impl Visitor for Rows {
    fn visit<T: Kind + Clone + PartialEq>(&mut self, name: &str, jti: &str, body: T) {
        for key in [&P256, &ED25519] {
            let made = key.make(&common_of(jti, &body), &body);
            let name = format!("{name}, {}", key.alg.write());
            let audience = [("audience", audience_of::<T>())];
            self.add(&name, T::TYP, "ok", made.as_str(), key, &audience);
        }
    }
}

fn wrong_receivers(rows: &mut Rows, text: &str) {
    let mut add = |name, expect, changed: &[(&str, &str)]| {
        rows.add(name, Permit::TYP, expect, text, &P256, changed);
    };
    add(
        "another type is expected",
        "type",
        &[("typ", Instruction::TYP)],
    );
    add(
        "another issuer is expected",
        "issuer",
        &[("issuer", AUDIENCE)],
    );
    add(
        "the key is not known",
        "key",
        &[("key_kid", "test-only-other")],
    );
    add(
        "the key belongs to another part",
        "key",
        &[("key_iss", AUDIENCE)],
    );
    let (alg, public) = (ED25519.alg.write(), ED25519.kid);
    add(
        "the key has another method",
        "key",
        &[("key_alg", &alg), ("key_public_of", public)],
    );
    add(
        "the receiver is not named",
        "audience",
        &[("audience", ISSUER)],
    );
    add(
        "the receiver belongs to another cell",
        "cell",
        &[("cell", OTHER_CELL)],
    );
    add(
        "the key belongs to another cell",
        "cell",
        &[("key_cell", OTHER_CELL)],
    );
    add("the receiver is in test", "environment", &[("env", "test")]);
    add(
        "before its start",
        "time",
        &[("now", "2026-12-22T09:15:04.119Z")],
    );
    let early = ("now", "2026-12-22T09:15:04.020Z");
    add(
        "as far before its start as is tolerated",
        "ok",
        &[early, ("tolerance_ms", "100")],
    );
    add(
        "further before its start than is tolerated",
        "time",
        &[early, ("tolerance_ms", "99")],
    );
    add(
        "at its end with a tolerance",
        "time",
        &[("now", ENDS), ("tolerance_ms", "5000")],
    );
    add("last moment", "ok", &[("now", "2026-12-23T09:15:04.119Z")]);
    add("at its end", "time", &[("now", ENDS)]);
    add("used before", "repeated", &[("register", "repeated")]);
    add(
        "the register does not answer",
        "unsure",
        &[("register", "unknown")],
    );
}

fn wrong_payloads(rows: &mut Rows, text: &str) {
    let header = P256.header(Permit::TYP);
    let payload = unbase64url(text.split('.').nth(1).unwrap());
    let mut add = |name, expect, text: &str| rows.add(name, Permit::TYP, expect, text, &P256, &[]);
    let turned = {
        let inside = payload.trim_start_matches('{').trim_end_matches('}');
        let (first, rest) = inside.split_once(',').unwrap();
        format!("{{{rest},{first}}}")
    };
    let both = format!(r#"["{TAP}","{AUDIENCE}"]"#);
    let changes = [
        ("members in another order", "form", turned),
        ("white space", "form", payload.replace("\":", "\": ")),
        (
            "a common member is missing",
            "form",
            payload.replace(r#""env":"live","#, ""),
        ),
        (
            "one audience as a text",
            "form",
            payload.replace(&both, &format!("\"{AUDIENCE}\"")),
        ),
        (
            "a member is missing",
            "content",
            payload.replace(r#""amount":"50000","#, ""),
        ),
        (
            "a member is unknown",
            "content",
            payload.replace('}', r#","zz":"1"}"#),
        ),
        (
            "an amount with a zero in front",
            "content",
            payload.replace("50000", "050000"),
        ),
        (
            "an amount of zero",
            "content",
            payload.replace("50000", "0"),
        ),
        (
            "a connector without operation",
            "content",
            payload.replace(r#""op":"transfer","#, ""),
        ),
        (
            "an ID of another kind",
            "content",
            payload.replace("prm_", "itr_"),
        ),
        (
            "the end before the start",
            "time",
            payload.replace(ENDS, "2026-12-21T09:15:04.120Z"),
        ),
        ("no milliseconds", "form", payload.replace("04.120Z", "04Z")),
    ];
    for (name, expect, changed) in changes {
        assert_ne!(changed, payload, "{name}");
        add(name, expect, &P256.sign_raw(&header, &changed));
    }
}

/// Statements about a person that no receiver accepts although the signature fits.
fn wrong_persons(rows: &mut Rows) {
    let mut add = |name: &str, typ: &str, right: &Statement<Unchecked>, from: &str, to: &str| {
        let payload = unbase64url(right.as_str().split('.').nth(1).unwrap());
        let changed = payload.replacen(from, to, 1);
        assert_ne!(changed, payload, "{name}");
        let text = ED25519.sign_raw(&ED25519.header(typ), &changed);
        let expect = if from == FIVE_MINUTES {
            "time"
        } else {
            "content"
        };
        let audience = [(
            "audience",
            if typ == Software::TYP { CELL } else { AUDIENCE },
        )];
        rows.add(name, typ, expect, &text, &ED25519, &audience);
    };
    let made = ED25519.make(&common_of("token-1", &session()), &session());
    let mut session = |name, from, to| add(name, Session::TYP, &made, from, to);
    session("a session of six minutes", FIVE_MINUTES, "09:21:04.120Z");
    session("a session in the app without a sign-in", "device", "none");
    session("a session of an unknown channel", r#""app""#, r#""web""#);
    session("a session in the role of staff", "customer", "staff");
    session(
        "a session in the app without a key",
        r#""cnf":""#,
        r#""cnf":"x"#,
    );
    session("a session for a staff person", "pty_", "stf_");
    let made = ED25519.make(&common_of("pin-1", &pin_proof()), &pin_proof());
    let mut pin = |name, from, to| add(name, PinProof::TYP, &made, from, to);
    pin("a PIN proof of six minutes", FIVE_MINUTES, "09:21:04.120Z");
    pin("a PIN proof for an unknown purpose", "approve", "pay");
    pin(
        "a PIN that is set in the future",
        "2026-10-01",
        "2026-12-24",
    );
    let start = UssdInput::start(w("operator-session-1"), &w("+251911223344"));
    let made = ED25519.make(&common_of("input-1", &start), &start);
    add(
        "an unknown input on USSD",
        UssdInput::TYP,
        &made,
        "start",
        "end",
    );
    let made = ED25519.make(&common_of(SOFTWARE_ID, &software()), &software());
    let mut software = |name, from, to| add(name, Software::TYP, &made, from, to);
    let one = format!(r#"["{CELL}"]"#);
    let two = format!(r#"["{CELL}","{AUDIENCE}"]"#);
    software("software for a second audience", &one, &two);
    software(
        "software with a jti that is no UUID",
        SOFTWARE_ID,
        "payment-1",
    );
    software(
        "software with a destination without a form",
        "bank:CBETETAA:",
        "",
    );
    software(
        "software with a hyphen in a number",
        "1000123456789",
        "1000-123456789",
    );
}

/// The end of a statement that lives five minutes.
const FIVE_MINUTES: &str = "09:20:04.120Z";

fn wrong_forms(rows: &mut Rows, text: &str) {
    let header = P256.header(Permit::TYP);
    let payload = unbase64url(text.split('.').nth(1).unwrap());
    let mut add = |name, expect, text: &str| rows.add(name, Permit::TYP, expect, text, &P256, &[]);
    for (name, expect, from, to) in [
        ("no method", "form", "ES256", "none"),
        ("another method in the header", "key", "ES256", "EdDSA"),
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
    ] {
        add(
            name,
            expect,
            &P256.sign_raw(&header.replace(from, to), &payload),
        );
    }
    let (signed, signature) = text.rsplit_once('.').unwrap();
    let foreign = base64url(&STRANGER.sign(signed.as_bytes()));
    add(
        "signature of another key",
        "signature",
        &format!("{signed}.{foreign}"),
    );
    let zero = base64url(&[0; 64]);
    add(
        "signature of zeros",
        "signature",
        &format!("{signed}.{zero}"),
    );
    let raised = payload.replace("50000", "50001");
    let changed = format!(
        "{}.{}.{signature}",
        base64url(header.as_bytes()),
        base64url(raised.as_bytes())
    );
    add("amount changed after the signature", "signature", &changed);
    add("signature missing", "form", signed);
    add("a part too many", "form", &format!("{text}.AAAA"));
    add("padding", "form", &format!("{text}=="));
    add(
        "too long",
        "size",
        &P256.sign_raw(&header, &payload.replace("key-1", &"k".repeat(8192))),
    );
}

#[test]
#[ignore = "writes the files that the other tests read"]
fn write_the_vectors() {
    write(
        "keys.json",
        &[&P256, &OTHER_P256, &ED25519, &STRANGER].map(key_row),
    );
    write("canonical.json", &canonical_rows());
    let mut rows = Rows::default();
    every_type(&mut rows);
    let made = P256.make(&common(PERMIT_ID), &permit());
    wrong_receivers(&mut rows, made.as_str());
    wrong_payloads(&mut rows, made.as_str());
    wrong_forms(&mut rows, made.as_str());
    wrong_persons(&mut rows);
    write("statements.json", &rows.0);
}
