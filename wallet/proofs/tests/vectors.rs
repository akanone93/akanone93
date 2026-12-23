// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The vectors in `vectors/`, for this library and for every other language.
//!
//! Each file is a JSON list with one object on each line. Every object is itself in canonical
//! form, so this test reads it with the library. `expect` is `ok` or the text of the refusal.
//!
//! * `keys.json`: the test keys as hex. They are published ones and protect nothing.
//! * `canonical.json`: `text` or, for bytes that are no text, `hex`.
//! * `statements.json`: `parts` joined by points are the statement; `key_…` is the only key the
//!   receiver knows, with the public bytes of the key `key_public_of` in `keys.json`;
//!   `register` is the answer of the register of used statements, and `tolerance_ms` says how far
//!   in the future the receiver accepts a statement.
//!
//! The files about confirmations are described in `confirm_vectors.rs`.
//!
//! `cargo test --test write_vectors -- --ignored` writes the files anew.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Algorithm, Connector, Cover, Draft, Expected, Gate, Instruction, Key, Keys, Kind, Object,
    Permit, PinProof, Root, Session, Software, StaffSession, Statement, Stop, Tolerance, Usage,
    UssdInput, Value, Witness,
};
use support::files::{joined, key_row, outcome, read, text};
use support::{ED25519, OTHER_P256, P256, STRANGER, unhex, w};

// Verifies: PRF-002, PRF-003.
#[test]
fn canonical_vectors_pass() {
    let (mut good, mut bad) = (0, 0);
    for mut row in read("canonical.json") {
        let (name, expect) = (text(&mut row, "name"), text(&mut row, "expect"));
        let bytes = match row.take("hex") {
            Some(Value::Text(digits)) => unhex(&digits),
            _ => text(&mut row, "text").into_bytes(),
        };
        row.finish().unwrap();
        let read = Object::read(&bytes, 256);
        assert_eq!(outcome(read.as_ref().err().copied()), expect, "{name}");
        if let Ok(object) = read {
            assert_eq!(object.write().into_bytes(), bytes, "{name}");
            good += 1;
        } else {
            bad += 1;
        }
    }
    assert!(good >= 5 && bad >= 20);
}

/// One line of `statements.json`.
struct Case {
    name: String,
    expect: String,
    statement: String,
    issuer: String,
    audience: String,
    cell: String,
    env: String,
    now: String,
    tolerance: String,
    register: Usage,
    key_kid: String,
    key_alg: String,
    key_iss: String,
    key_cell: String,
    key_public: String,
}

impl Case {
    fn check<T: Kind>(&self) {
        let mut entry = read("keys.json")
            .into_iter()
            .find_map(|mut entry| (text(&mut entry, "kid") == self.key_public).then_some(entry));
        let public = unhex(&text(
            entry.as_mut().expect("a key of keys.json"),
            "public_hex",
        ));
        let (kid, alg) = (w(&self.key_kid), w(&self.key_alg));
        let key = Key::new::<T>(kid, alg, w(&self.key_iss), w(&self.key_cell), &public).unwrap();
        let cell = w(&self.cell);
        let expected = Expected {
            issuer: &self.issuer,
            audience: &self.audience,
            cell: &cell,
            env: w(&self.env),
            now: w(&self.now),
            tolerance: Tolerance::from_millis(self.tolerance.parse().unwrap()).unwrap(),
        };
        let keys = Keys::new(vec![key]).unwrap();
        let received = Statement::received(self.statement.clone());
        let result = received.check::<T>(&expected, &keys, |_| self.register);
        assert_eq!(
            outcome(result.as_ref().err().copied()),
            self.expect,
            "{}",
            self.name
        );
        if let Ok(checked) = result {
            let (kid, alg): (_, Algorithm) = (w(&self.key_kid), w(&self.key_alg));
            let draft = Draft::new(alg, &kid, checked.common(), checked.body()).unwrap();
            let (signed, _) = self.statement.rsplit_once('.').unwrap();
            assert_eq!(draft.bytes(), signed.as_bytes(), "{}", self.name);
        }
    }
}

// Verifies: PRF-001, PRF-002, PRF-014.
#[test]
fn statement_vectors_pass() {
    for mut row in read("statements.json") {
        let statement = joined(&mut row, "parts").expect("the parts");
        let register = match text(&mut row, "register").as_str() {
            "first" => Usage::First,
            "repeated" => Usage::Repeated,
            "unknown" => Usage::Unknown,
            other => panic!("{other}"),
        };
        let typ = text(&mut row, "typ");
        let mut take = |name| text(&mut row, name);
        let case = Case {
            name: take("name"),
            expect: take("expect"),
            statement,
            issuer: take("issuer"),
            audience: take("audience"),
            cell: take("cell"),
            env: take("env"),
            now: take("now"),
            tolerance: take("tolerance_ms"),
            register,
            key_kid: take("key_kid"),
            key_alg: take("key_alg"),
            key_iss: take("key_iss"),
            key_cell: take("key_cell"),
            key_public: take("key_public_of"),
        };
        row.finish().unwrap();
        match typ.as_str() {
            Instruction::TYP => case.check::<Instruction>(),
            Permit::TYP => case.check::<Permit>(),
            Gate::TYP => case.check::<Gate>(),
            Connector::TYP => case.check::<Connector>(),
            Cover::TYP => case.check::<Cover>(),
            Stop::TYP => case.check::<Stop>(),
            Root::TYP => case.check::<Root>(),
            Witness::TYP => case.check::<Witness>(),
            Session::TYP => case.check::<Session>(),
            StaffSession::TYP => case.check::<StaffSession>(),
            PinProof::TYP => case.check::<PinProof>(),
            UssdInput::TYP => case.check::<UssdInput>(),
            Software::TYP => case.check::<Software>(),
            other => panic!("{other}"),
        }
    }
}

// Verifies: PRF-002.
#[test]
fn key_vectors_are_the_keys_of_the_tests() {
    let rows: Vec<String> = read("keys.json").iter().map(Object::write).collect();
    let keys: Vec<String> = [&P256, &OTHER_P256, &ED25519, &STRANGER]
        .map(key_row)
        .map(|key| key.write())
        .into();
    assert_eq!(rows, keys);
}
