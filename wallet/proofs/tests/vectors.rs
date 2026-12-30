// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The vectors in `vectors/`, for this library and for every other language.
//!
//! Each file is a JSON list with one object on each line. Every object is itself in canonical
//! form, so this test reads it with the library. `expect` is `ok` or the text of the refusal.
//!
//! * `keys.json`: the test keys as hex. They are published ones and protect nothing.
//! * `canonical.json`: `text` or, for bytes that are no text, `hex`.
//! * `statements.json`: `parts` joined by points are the statement, or `filled` says how many
//!   letters `A` stand for it. `key_…` is the key that the receiver knows, with the public bytes of
//!   the key `key_public_of` in `keys.json`. `register` is the answer of the register of used
//!   statements, and `tolerance_ms` says how far in the future the receiver accepts a statement.
//!   With `second_parts` a second signature is checked; its key is `second_public_of`, registered
//!   under its own name and otherwise like the first, but for `second_key_cell` where that is
//!   given. A good line has the `hash` of the complete
//!   statement and in `values` what every member says, as `name=value`; the values of a list have
//!   their place behind the name, as in `aud[0]`.
//! * `registrations.json`: keys that somebody wants to register, read by `keys.rs`.
//!
//! The files about confirmations are described in `confirm_vectors.rs`.
//!
//! `cargo test --test write_vectors -- --ignored` writes the files anew.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    CardAsk, Channel, Closed, Connector, Env, Exit, Gate, Instruction, Kind as _, Match, Object,
    PersonWay, PinChannel, PinProof, PinPurpose, PinWay, ProofClass, Restriction, Role, SeenResult,
    ServiceLevel, Session, SignInWay, Stop, UssdInput, UssdInputKind, Value,
};
use support::cases::{Case, RightCases};
use support::files::{key_row, outcome, read, text};
use support::wrong_cases::wrong_cases;
use support::{ED25519, OTHER_P256, P256, STRANGER, every_type, unhex};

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
    assert_eq!((good, bad), (9, 40));
}

/// The names of all lines and what is expected of them.
fn outline(cases: &[Case]) -> Vec<(String, String, String)> {
    let fact = |case: &Case, name| case.fact(name).to_owned();
    cases
        .iter()
        .map(|case| (fact(case, "name"), fact(case, "typ"), fact(case, "expect")))
        .collect()
}

fn statement_cases() -> Vec<Case> {
    read("statements.json")
        .into_iter()
        .map(Case::from_row)
        .collect()
}

// Verifies: PRF-001, PRF-002, PRF-014. The file holds every case of the tests in the same order,
// so no line can be lost.
#[test]
fn statement_vectors_pass() {
    let cases = statement_cases();
    for case in &cases {
        case.run();
    }
    let mut made = RightCases::default();
    every_type(&mut made);
    let right = made.cases.len();
    made.cases.extend(wrong_cases());
    assert_eq!(outline(&cases), outline(&made.cases));
    assert_eq!((right, cases.len()), (80, 225));
}

/// Whether a good line of the file has each code of an enumeration under this name.
fn says_every<T: Closed>(cases: &[Case], members: &[&str], prefix: &str) {
    for value in T::ALL {
        let code = value.write();
        let wanted = members
            .iter()
            .map(|member| format!("{member}={prefix}{code}"));
        let wanted: Vec<String> = wanted.collect();
        let found = cases
            .iter()
            .flat_map(Case::values)
            .any(|said| wanted.contains(said));
        assert!(found, "no good line says {wanted:?}");
    }
}

fn of_type(cases: &[Case], typ: &str) -> Vec<Case> {
    let typed = cases.iter().filter(|case| case.fact("typ") == typ);
    typed.cloned().collect()
}

// Verifies: PRF-002. Two codes that are exchanged would pay twice in another language, so each
// one stands in a line that says what it means.
#[test]
fn every_code_stands_in_a_good_line() {
    let cases = statement_cases();
    says_every::<Env>(&cases, &["env"], "");
    let of = |typ| of_type(&cases, typ);
    says_every::<Exit>(&of(Instruction::TYP), &["exit"], "");
    says_every::<ProofClass>(&of(Instruction::TYP), &["class"], "");
    says_every::<Match>(&of(Connector::TYP), &["match"], "");
    says_every::<SeenResult>(&of(Connector::TYP), &["result"], "");
    says_every::<CardAsk>(&of(Connector::TYP), &["asks"], "");
    says_every::<PersonWay>(&of(Connector::TYP), &["way"], "");
    says_every::<Restriction>(&of(Stop::TYP), &["action"], "");
    says_every::<ServiceLevel>(&of(Stop::TYP), &["level"], "");
    says_every::<Role>(&of(Session::TYP), &["role"], "");
    says_every::<Channel>(&of(Session::TYP), &["chan"], "");
    says_every::<SignInWay>(&of(Session::TYP), &["way"], "");
    says_every::<PinPurpose>(&of(PinProof::TYP), &["purpose"], "");
    says_every::<PinChannel>(&of(PinProof::TYP), &["channel"], "");
    says_every::<PinWay>(&of(PinProof::TYP), &["pin_way"], "");
    says_every::<UssdInputKind>(&of(UssdInput::TYP), &["kind"], "");
    let says = |typ: &str, line: &str| {
        let found = of_type(&cases, typ)
            .iter()
            .any(|case| case.values().iter().any(|said| said.starts_with(line)));
        assert!(found, "no good line says {line}");
    };
    for kind in [
        "inbound", "payee", "debit", "outcome", "hold", "card", "person",
    ] {
        says(Connector::TYP, &format!("kind={kind}"));
    }
    for result in ["answered", "no_answer"] {
        says(Gate::TYP, &format!("result={result}"));
    }
    says(Stop::TYP, "action=lift");
    for scope in [
        "cell",
        "exit:",
        "connector:",
        "part:",
        "module:",
        "party:",
        "account:",
        "key:",
        "release:",
    ] {
        says(Stop::TYP, &format!("scope={scope}"));
    }
}

// Verifies: PRF-002. Each refusal of the check stands in the file.
#[test]
fn every_refusal_of_a_statement_stands_in_the_file() {
    let cases = statement_cases();
    for refusal in [
        "size",
        "form",
        "type",
        "issuer",
        "key",
        "signature",
        "audience",
        "cell",
        "environment",
        "time",
        "repeated",
        "conflict",
        "unsure",
        "content",
        "scope",
    ] {
        assert!(
            cases.iter().any(|case| case.fact("expect") == refusal),
            "{refusal}"
        );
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
