// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the files in `vectors/`. The tests of `vectors.rs` read them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::Object;
use support::cases::{Case, RightCases};
use support::files::{key_row, row, write};
use support::registrations::{facts, registrations};
use support::wrong_cases::wrong_cases;
use support::{ED25519, OTHER_P256, P256, STRANGER, every_type};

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

#[test]
#[ignore = "writes the files that the other tests read"]
fn write_the_vectors() {
    write(
        "keys.json",
        &[&P256, &OTHER_P256, &ED25519, &STRANGER].map(key_row),
    );
    write("canonical.json", &canonical_rows());
    let keys = registrations();
    let keys = keys.iter().map(|key| {
        let facts = facts(key);
        row(&facts
            .each_ref()
            .map(|(name, value)| (*name, value.as_str())))
    });
    write("registrations.json", &keys.collect::<Vec<_>>());
    let mut right = RightCases::default();
    every_type(&mut right);
    let rows = right
        .cases
        .iter()
        .chain(&wrong_cases())
        .map(Case::row)
        .collect::<Vec<_>>();
    write("statements.json", &rows);
}
