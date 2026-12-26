// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payloads that are changed and signed again, so that every check before the content is passed.
//! What the library accepts, it writes back with the same bytes: no member is overlooked, and no
//! two payloads mean the same.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::collections::BTreeMap;

use proofs::{Expected, Keys, Object, Refusal, Statement, Value};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::wrong_cases::payload_of;
use support::{
    CELL, ED25519, ISSUER, Judged, P256, Register, Visitor, audience_of, common_of, every_type,
    expected, needs_two, w,
};

const LIMIT: usize = 1 << 20;

/// One right payload, and the check of its type, which gives back what the checked parts say.
struct Sample {
    name: String,
    typ: &'static str,
    payload: String,
    judge: fn(&str) -> Result<String, Refusal>,
}

struct Samples(Vec<Sample>);

impl Visitor for Samples {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T) {
        let made = ED25519.make(&common_of(jti, &body), &body);
        self.0.push(Sample {
            name: name.to_owned(),
            typ: T::TYP,
            payload: payload_of(made.as_str()),
            judge: judged::<T>,
        });
    }
}

fn judged<T: Judged>(payload: &str) -> Result<String, Refusal> {
    let signed =
        |key: &support::TestKey| Statement::received(key.sign_raw(&key.header(T::TYP), payload));
    let second = needs_two::<T>().then(|| signed(&P256));
    let cell = w(CELL);
    let expected = Expected {
        audience: audience_of::<T>(),
        ..expected(&cell)
    };
    let keys = [&ED25519, &P256].map(|key| key.entry::<T>(ISSUER, CELL));
    let keys = Keys::new(keys.into()).unwrap();
    let text = signed(&ED25519);
    let checked = T::judge(text, second.as_ref(), &expected, &keys, Register::First)?;
    let again = ED25519.make(checked.common(), checked.body());
    Ok(payload_of(again.as_str()))
}

fn samples() -> Vec<Sample> {
    let mut samples = Samples(Vec::new());
    every_type(&mut samples);
    samples.0
}

/// Every member that the test knows by name, with its value. Nothing else is in the payload.
fn members(payload: &str) -> BTreeMap<String, Value> {
    let mut object = Object::read(payload.as_bytes(), LIMIT).unwrap();
    let names = payload.split('"').filter(|name| !name.is_empty());
    let members = names
        .filter_map(|name| Some((name.to_owned(), object.take(name)?)))
        .collect();
    object.finish().expect("a member with a name of its own");
    members
}

fn written(members: &BTreeMap<String, Value>) -> Option<String> {
    let mut object = Object::new();
    for (name, value) in members {
        object.put(name, value.clone()).ok()?;
    }
    Some(object.write())
}

/// Refused, or accepted with the same bytes.
fn holds(sample: &Sample, members: &BTreeMap<String, Value>) -> Option<Refusal> {
    let payload = written(members)?;
    match (sample.judge)(&payload) {
        Ok(again) => {
            assert!(again == payload, "{}: another payload", sample.name);
            None
        }
        Err(refusal) => Some(refusal),
    }
}

/// The members that the contract lets a statement leave out. Without `evidence` a lift needs two
/// staff signatures instead.
fn may_be_absent(sample: &Sample, name: &str) -> bool {
    match sample.typ {
        "wallet-connector" => name == "content",
        "wallet-session" => name == "for",
        "wallet-stop" => ["until", "evidence"].contains(&name),
        _ => false,
    }
}

// Verifies: PRF-001, PRF-003.
#[test]
fn no_member_can_be_left_out_or_renamed() {
    let mut count = 0_usize;
    for sample in samples() {
        let right = members(&sample.payload);
        assert_eq!(holds(&sample, &right), None, "{}", sample.name);
        for name in right.keys() {
            let place = format!("{}, {name}", sample.name);
            let mut without = right.clone();
            let value = without.remove(name).unwrap();
            let missing = holds(&sample, &without);
            assert!(missing.is_some() || may_be_absent(&sample, name), "{place}");
            without.insert(format!("{name}x"), value);
            assert!(holds(&sample, &without).is_some(), "{place}");
            count += 1;
        }
    }
    assert!(count > 800, "{count}");
}

/// One sample for each type and kind, that is for each set of members with its codes.
fn different(samples: Vec<Sample>) -> Vec<Sample> {
    let mut seen = Vec::new();
    let mut first = samples;
    first.retain(|sample| {
        let mut members = members(&sample.payload);
        let codes = ["kind", "action", "result"].map(|name| members.remove(name));
        let names: Vec<String> = members.into_keys().collect();
        let set = (sample.typ, names, codes);
        let new = !seen.contains(&set);
        if new {
            seen.push(set);
        }
        new
    });
    first
}

// Verifies: PRF-001, PRF-003. Each member gets the value of each other member of the statement.
// Verifies: VER-091.
#[test]
fn a_value_in_the_place_of_another_is_never_misread() {
    let mut contents = 0_usize;
    for sample in different(samples()) {
        let right = members(&sample.payload);
        for name in right.keys() {
            for other in right.values() {
                let mut changed = right.clone();
                changed.insert(name.clone(), other.clone());
                let refusal = holds(&sample, &changed);
                contents += usize::from(refusal == Some(Refusal::Content));
            }
        }
    }
    assert!(contents > 1_000, "{contents}");
}

fn changed_text(text: &str, place: prop::sample::Index, letter: char, how: u8) -> String {
    let mut letters: Vec<char> = text.chars().collect();
    let at = place.index(letters.len());
    match how {
        0 => *letters.get_mut(at).unwrap() = letter,
        1 => letters.insert(at, letter),
        2 => letters.push(letter),
        _ => drop(letters.remove(at)),
    }
    letters.into_iter().collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        rng_seed: RngSeed::Fixed(11),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    // Verifies: PRF-001, PRF-003.
    #[test]
    fn a_changed_letter_is_refused_or_kept(
        (which, member, entry, place) in any::<(
            prop::sample::Index, prop::sample::Index, prop::sample::Index, prop::sample::Index,
        )>(),
        letter in prop_oneof!["[0-9a-zA-Z:/_. -]", any::<char>().prop_map(String::from)],
        how in 0_u8..4,
    ) {
        thread_local!(static SAMPLES: Vec<Sample> = samples());
        SAMPLES.with(|samples| {
            let sample = which.get(samples);
            let mut changed = members(&sample.payload);
            let name = member.get(&changed.keys().cloned().collect::<Vec<_>>()).clone();
            let letter = letter.chars().next().unwrap();
            match changed.get_mut(&name).unwrap() {
                Value::Text(text) => *text = changed_text(text, place, letter, how),
                Value::List(texts) => {
                    let at = entry.index(texts.len());
                    let text = texts.get_mut(at).unwrap();
                    *text = changed_text(text, place, letter, how);
                }
            }
            holds(sample, &changed);
        });
    }
}
