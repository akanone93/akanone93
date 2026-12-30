// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a newer sender may add, what a text may hold, and what is shown of it.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kit_contract::{
    Base64, Body, Code, Confirmation, FilePart, Hash, Masked, PartContent, PersonalNote,
    PersonalText, Rule, Token, Value, WebAddress, Wire,
};
use serde_json::json;

kit_contract::message! {
    /// The inner message.
    pub struct Inner {
        /// A number.
        number: u32,
    }

    /// A message with inner ones.
    pub struct Outer {
        /// One.
        inner: Inner,
        /// Several.
        many: Vec<Inner>,
        /// More than usual.
        contacts: Vec<Hash> [2000],
        /// Fewer than usual.
        few: Vec<Code> [2],
    }
}

kit_contract::choice! {
    /// A text of a person or a number.
    pub enum Said {
        /// One line.
        Name(PersonalText) = "name";
        /// Several lines.
        Note(PersonalNote) = "note";
        /// A message.
        Inner(Inner) = "inner";
    }
}

fn outer() -> Value {
    json!({ "inner": { "number": 1 }, "many": [{ "number": 2 }] })
}

// Verifies: ARC-006, ARC-007.
#[test]
fn an_answer_can_have_new_fields_and_a_request_cannot() {
    let mut outside = outer();
    outside["added"] = json!({ "any": 1 });
    let mut inside = outer();
    inside["inner"]["added"] = json!(1);
    let mut listed = outer();
    listed["many"][0]["added"] = json!(1);
    for value in [outside, inside, listed] {
        assert_eq!(Outer::read(value.clone()).unwrap_err().rule, Rule::Unknown);
        assert_eq!(Outer::accept(value).unwrap().write(), outer());
    }
    // Nothing else is forgiven in an answer.
    let wrong = json!({ "inner": { "number": "1" } });
    assert_eq!(Outer::accept(wrong).unwrap_err().rule, Rule::Form);
    let one = json!({ "inner": { "number": 1 }, "added": "a" });
    assert!(Said::read(one.clone()).is_err() && Said::accept(one).is_ok());
    let two = json!({ "inner": { "number": 1 }, "name": "a" });
    assert!(Said::accept(two).is_err() && Said::accept(json!({ "added": 1 })).is_err());
}

// Verifies: ARC-007.
#[test]
fn a_list_ends_at_the_number_of_its_definition() {
    let hash = "0".repeat(64);
    let with = |name: &str, item: &str, count: usize| {
        let mut value = outer();
        value[name] = json!(vec![item; count]);
        Outer::read(value).is_ok()
    };
    assert!(with("contacts", &hash, 2000) && !with("contacts", &hash, 2001));
    assert!(with("few", "a", 2) && !with("few", "a", 3));
}

// Verifies: ARC-071.
#[test]
fn a_code_takes_no_telephone_account_or_card_number() {
    for (text, fits) in [
        ("transfer:1", true),
        ("ledger.v1/123456", true),
        ("payment:mov_01jv000000e00800000000000a", true),
        ("item/00000000-0000-4000-8000-000000000021", true),
        ("item/00000000-0000-4000-8000-00000000002", false),
        ("1234567", false),
        ("tel:237650000001", false),
        ("+4912", false),
        ("card-4111111111111111", false),
        ("mov_01jv000000e0080000000000", false),
    ] {
        assert_eq!(Code::parse(text).is_ok(), fits, "{text}");
    }
}

// Verifies: ARC-071.
#[test]
fn nothing_secret_or_personal_is_shown() {
    let secret = "c2VjcmV0";
    let address = format!("https://a.example/{secret}");
    let shown = [
        format!("{:?}", Token::parse(secret).unwrap()),
        format!("{:?}", Base64::parse(secret).unwrap()),
        format!("{:?}", PartContent::parse(secret).unwrap()),
        format!("{:?}", Masked::parse(secret).unwrap()),
        format!("{:?}", WebAddress::parse(&address).unwrap()),
        format!("{:?}", PersonalNote::parse(secret.to_owned()).unwrap()),
        format!("{:?}", Said::read(json!({ "name": secret })).unwrap()),
        format!("{:?}", Body::new(json!({ "name": secret }))),
    ];
    for text in shown {
        assert!(!text.contains(secret), "{text}");
    }
}

// Verifies: PTY-106.
#[test]
fn a_note_keeps_its_line_breaks_and_a_name_has_none() {
    for text in ["one\ntwo", "one\r\ntwo\n", &"a".repeat(10_000)] {
        let note = PersonalNote::read(json!(text)).unwrap();
        assert_eq!(note.write(), json!(text));
        assert!(PersonalText::read(json!(text)).is_err());
    }
    for text in [
        "",
        "a\rb",
        "a\tb",
        "a\u{1b}[0m",
        "a\u{0}",
        &"a".repeat(10_001),
    ] {
        assert!(PersonalNote::read(json!(text)).is_err(), "{text:?}");
    }
    assert!(Masked::read(json!("•••• 4821")).is_ok());
    assert!(Masked::read(json!("a\nb")).is_err());
}

// Verifies: ARC-018.
#[test]
fn only_the_first_part_of_a_file_says_what_the_file_is() {
    let head = json!({ "kind": "letter", "mediaType": "image/jpeg", "sizeBytes": "2",
        "sha256": "0".repeat(64) });
    for (part, fits) in [
        (json!({ "content": "YWI=", "head": head }), true),
        (json!({ "position": 1, "content": "YWI=" }), true),
        (json!({ "content": "YWI=" }), false),
        (
            json!({ "position": 1, "content": "YWI=", "head": head }),
            false,
        ),
    ] {
        let part = FilePart::read(part).unwrap().checked();
        assert_eq!(part.is_ok(), fits, "{part:?}");
    }
    let largest = "A".repeat(1_398_102) + "==";
    assert!(PartContent::parse(&largest).is_ok(), "1 MiB");
    let larger = "A".repeat(1_398_103) + "=";
    assert!(PartContent::parse(&larger).is_err(), "one byte more");
}

// Verifies: ARC-091.
#[test]
fn a_confirmation_is_read_whole_or_not_at_all() {
    let whole = json!({ "method": "CONFIRMATION_METHOD_PIN", "content": "YWI=", "shown": "YWI=",
        "challenge": "YWI=", "key": "a", "device": "b", "pinProof": "YWI=" });
    assert_eq!(Confirmation::read(whole.clone()).unwrap().write(), whole);
    for name in ["method", "content", "shown", "challenge", "key", "device"] {
        let mut without = whole.clone();
        without.as_object_mut().unwrap().remove(name);
        assert_eq!(Confirmation::read(without).unwrap_err().rule, Rule::Missing);
    }
}
