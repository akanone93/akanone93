// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The canonical form: one form for each content, and nothing else is read.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use proofs::{Object, Refusal, Value, Word as _};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

fn fixed(seed: u64) -> ProptestConfig {
    ProptestConfig {
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

fn text() -> impl Strategy<Value = String> {
    let letter = prop_oneof![
        any::<char>(),
        proptest::char::range('\0', '\u{7f}'),
        proptest::sample::select(vec!['"', '\\', '/', '\u{7f}', '\u{2028}', '\u{10ffff}'])
    ];
    proptest::collection::vec(letter, 1..6).prop_map(|letters| letters.into_iter().collect())
}

/// The value of a member as a test may print it: whether it is a list, and its texts.
type Members = BTreeMap<String, (bool, Vec<String>)>;

fn members() -> impl Strategy<Value = Members> {
    let one = text().prop_map(|text| (false, vec![text]));
    let list = proptest::collection::vec(text(), 1..4).prop_map(|texts| (true, texts));
    proptest::collection::btree_map(text(), prop_oneof![one, list], 0..5)
}

fn object(members: &Members) -> Object {
    let mut object = Object::new();
    for (name, (list, texts)) in members {
        let value = if *list {
            Value::List(texts.clone())
        } else {
            Value::Text(texts.concat())
        };
        object.put(name, value).unwrap();
    }
    object
}

/// The same content in ordinary JSON, with one choice of freedom that JSON allows.
fn loose(members: &Members, freedom: u8) -> String {
    let space = if freedom == 0 { " " } else { "" };
    let quote = |text: &String| {
        let escaped = |unit: u16| match freedom {
            1 => format!("\\u{unit:04x}").into_bytes(),
            _ => format!("\\u{unit:04X}").into_bytes(),
        };
        if freedom == 1 || freedom == 2 {
            let escaped = text.encode_utf16().flat_map(escaped).collect();
            return format!("\"{}\"", String::from_utf8(escaped).unwrap());
        }
        let mut one = Object::new();
        one.put("a", Value::Text(text.clone())).unwrap();
        one.write()
            .trim_start_matches(r#"{"a":"#)
            .trim_end_matches('}')
            .to_owned()
    };
    let mut parts: Vec<String> = members
        .iter()
        .map(|(name, (list, texts))| {
            let texts = texts.iter().map(quote).collect::<Vec<String>>().join(",");
            let value = if *list { format!("[{texts}]") } else { texts };
            format!("{}:{space}{value}", quote(name))
        })
        .collect();
    if freedom == 3 {
        parts.reverse();
    }
    format!("{{{}}}", parts.join(","))
}

proptest! {
    #![proptest_config(fixed(3))]

    // Verifies: PRF-003.
    #[test]
    fn writing_and_reading_gives_the_same_members_and_bytes(members in members()) {
        let object = object(&members);
        let bytes = object.write();
        let read = Object::read(bytes.as_bytes(), bytes.len()).unwrap();
        prop_assert!(read == object);
        prop_assert_eq!(read.write(), bytes);
    }

    // Verifies: PRF-003.
    #[test]
    fn another_form_of_the_same_content_is_refused(members in members(), freedom in 0_u8..4) {
        let canonical = object(&members).write();
        let other = loose(&members, freedom);
        if other != canonical {
            let refused = Object::read(other.as_bytes(), other.len()).err();
            prop_assert_eq!(refused, Some(Refusal::Form));
        }
    }

    // Verifies: PRF-003.
    #[test]
    fn what_is_accepted_after_an_edit_is_written_the_same(
        members in members(), place in any::<prop::sample::Index>(), byte in any::<u8>(), way in 0..3
    ) {
        let mut bytes = object(&members).write().into_bytes();
        let place = place.index(bytes.len());
        match way {
            0 => *bytes.get_mut(place).unwrap() = byte,
            1 => bytes.insert(place, byte),
            _ => { bytes.remove(place); }
        }
        if let Ok(read) = Object::read(&bytes, bytes.len()) {
            prop_assert_eq!(read.write().into_bytes(), bytes);
        }
    }

    // Verifies: PRF-003.
    #[test]
    fn arbitrary_bytes_do_no_harm(bytes in any::<Vec<u8>>()) {
        if let Ok(read) = Object::read(&bytes, bytes.len()) {
            prop_assert_eq!(read.write().into_bytes(), bytes);
        }
    }
}

// Verifies: PRF-003.
#[test]
fn values_that_the_form_does_not_know_are_not_built() {
    let mut object = Object::new();
    let text = |text: &str| Value::Text(text.to_owned());
    object.put("a", text("1")).unwrap();
    assert_eq!(object.put("a", text("2")), Err(Refusal::Content));
    for value in [
        text(""),
        Value::List(vec![]),
        Value::List(vec![String::new()]),
    ] {
        assert_eq!(Object::new().put("a", value), Err(Refusal::Content));
    }
    assert_eq!(Object::new().put("", text("1")), Err(Refusal::Content));
}

// Verifies: PRF-003.
#[test]
fn size_and_depth_are_limited() {
    let bytes = br#"{"a":"b"}"#;
    assert!(Object::read(bytes, bytes.len()).is_ok());
    assert_eq!(
        Object::read(bytes, bytes.len() - 1).err(),
        Some(Refusal::Size)
    );
    let deep = "[".repeat(1_000_000);
    let deep = format!(r#"{{"a":{deep}"#);
    assert_eq!(
        Object::read(deep.as_bytes(), deep.len()).err(),
        Some(Refusal::Form)
    );
}

// Verifies: PRF-003.
#[test]
fn values_have_one_written_form() {
    fn refused<W: proofs::Word>(texts: &[&str]) {
        for text in texts {
            assert!(W::read(text).is_err(), "{text:?} was accepted");
        }
    }
    refused::<u64>(&[
        "",
        "+1",
        "01",
        "-1",
        " 1",
        "1.0",
        "1e3",
        "18446744073709551616",
    ]);
    refused::<proofs::Amount>(&["0", "-5", "+5", "05", "9223372036854775808"]);
    refused::<proofs::Currency>(&["etb", "ET", "ETBB", "E1B"]);
    refused::<proofs::PartyId>(&[
        "mov_01jv0000000000000000000000",
        "pty_01JV0000000000000000000000",
        "pty_81jv0000000000000000000000",
        "pty_01jv000000000000000000000",
        "pty_01jv000000000000000000000l",
    ]);
    refused::<proofs::Instant>(&[
        "2026-02-29T00:00:00.000Z",
        "2026-13-01T00:00:00.000Z",
        "2026-12-00T00:00:00.000Z",
        "2026-12-22T24:00:00.000Z",
        "2026-12-22T09:60:00.000Z",
        "2026-12-22T09:15:60.000Z",
        "2026-12-22T09:15:04Z",
        "2026-12-22T09:15:04.12Z",
        "2026-12-22T09:15:04.120z",
        "2026-12-22 09:15:04.120Z",
        "2026-12-22T09:15:04.120+00:00",
        "+026-12-22T09:15:04.120Z",
        "1969-12-31T23:59:59.999Z",
    ]);
    refused::<proofs::Hash>(&["", "AAAA", "47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFV"]);
    refused::<proofs::Scope>(&["cell:", "exit:", "exit:post", "party:x", "other:x", "Cell"]);
}

// Verifies: PRF-003. An entry of a cover names its currency; without a known one, or with an
// amount below zero, it is refused.
#[test]
fn an_entry_of_a_cover_names_its_currency() {
    let entry = |rest: &str| {
        format!("lac_01jv0000000000000000000000/pty_01jv0000000000000000000000/{rest}")
    };
    let good = entry("ETB/1/2");
    assert_eq!(proofs::Covered::read(&good).unwrap().write(), good);
    let bad = [
        "1/2",
        "XXX/1/2",
        "etb/1/2",
        "/1/2",
        "ETB/-1/2",
        "ETB/+1/2",
        "ETB/01/2",
        "ETB/1",
        "ETB/1/2/3",
        "1/ETB/2",
    ]
    .map(entry);
    for text in bad {
        let read = proofs::Covered::read(&text);
        assert_eq!(read.err(), Some(Refusal::Content), "{text}");
    }
}

// Verifies: PRF-003.
#[test]
fn known_instants_have_their_known_numbers() {
    for (text, millis) in [
        ("1970-01-01T00:00:00.000Z", 0),
        ("2000-02-29T00:00:00.000Z", 951_782_400_000),
        ("2026-12-22T09:15:04.120Z", 1_797_930_904_120),
        ("9999-12-31T23:59:59.999Z", 253_402_300_799_999),
    ] {
        let instant = proofs::Instant::read(text).unwrap();
        assert_eq!(instant.as_millis(), millis, "{text}");
        assert_eq!(instant.write(), text);
    }
    assert!(proofs::Instant::from_millis(253_402_300_800_000).is_err());
}

proptest! {
    #![proptest_config(fixed(4))]

    // Verifies: PRF-003.
    #[test]
    fn every_instant_comes_back(millis in 0_u64..=253_402_300_799_999) {
        let instant = proofs::Instant::from_millis(millis).unwrap();
        prop_assert_eq!(proofs::Instant::read(&instant.write()), Ok(instant));
    }
}
