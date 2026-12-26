// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which keys a receiver takes into its register, and which signatures of them count.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use proofs::{
    Algorithm, Amount, Checked, Draft, Env, Instruction, Key, Keys, Permit, PersonKey, Refusal,
    Statement,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::files::{outcome, read, text};
use support::registrations::{facts, registrations};
use support::{
    CELL, ED25519, ISSUER, Judged as _, OTHER_CELL, OTHER_P256, P256, PERMIT_ID, Register, TestKey,
    accept, base64url, common, expected, permit, right, unhex, w, with_s,
};

fn register(alg: Algorithm, iss: &str, cell: &str, env: Env, public: &[u8]) -> Option<Refusal> {
    Key::new::<Permit>(w("k"), alg, w(iss), w(cell), env, public).err()
}

// Verifies: PRF-001, PRF-014. Only the one text of a genuine point can be registered.
#[test]
fn a_key_is_checked_when_it_is_registered() {
    let lines = registrations();
    for line in &lines {
        let refusal = register(line.alg, &line.iss, line.cell, w(line.env), &line.public);
        assert_eq!(outcome(refusal), line.expect, "{}", line.name);
        if line.alg == Algorithm::Es256 {
            let person = PersonKey::new(&line.public).err();
            assert_eq!(outcome(person), line.expect, "{}", line.name);
        }
    }
    for alg in [Algorithm::Es256, Algorithm::EdDsa] {
        let refusal = register(alg, ISSUER, CELL, Env::Live, &[]);
        assert_eq!(refusal, Some(Refusal::Key));
    }
}

// Verifies: PRF-001, PRF-002, PRF-014.
#[test]
fn registration_vectors_pass() {
    let lines = registrations();
    let mut rows = read("registrations.json");
    assert_eq!((rows.len(), lines.len()), (56, 56));
    for (row, line) in rows.iter_mut().zip(&lines) {
        let facts = facts(line);
        for (name, value) in &facts {
            assert_eq!(text(row, name), *value, "{}", line.name);
        }
        let [alg, cell, env, expect, iss, _, public] = facts.map(|(_, value)| value);
        let refusal = register(w(&alg), &iss, &cell, w(&env), &unhex(&public));
        assert_eq!(outcome(refusal), expect, "{}", line.name);
    }
}

// Verifies: PRF-001. The two values of `s` are two texts of one signature. Only one counts.
#[test]
fn a_signature_with_a_high_s_is_refused() {
    let keys = P256.keys::<Permit>();
    let text = right(&P256);
    let (signed, _) = text.rsplit_once('.').unwrap();
    for _ in 0..20 {
        let signature = P256.sign(signed.as_bytes());
        let judged = |high| {
            let letters = base64url(&with_s(signature, high));
            accept::<Permit>(&format!("{signed}.{letters}"), &keys).err()
        };
        assert_eq!(judged(false), None);
        assert_eq!(judged(true), Some(Refusal::Signature));
    }
}

// Verifies: PRF-001. The key service can give either value of `s`; what leaves here has the low
// one, and both give the same text.
#[test]
fn the_maker_writes_the_low_s() {
    let keys = P256.keys::<Permit>();
    let draft = || Draft::new(P256.alg, &w(P256.kid), &common(PERMIT_ID), &permit()).unwrap();
    for _ in 0..20 {
        let signature = P256.sign(draft().bytes());
        let made = |high| draft().sign(&with_s(signature, high)).unwrap();
        assert_eq!(made(false).as_str(), made(true).as_str());
        assert_eq!(accept::<Permit>(made(true).as_str(), &keys).err(), None);
    }
}

// Verifies: PRF-001, PRF-014.
#[test]
fn a_signature_of_another_length_is_not_joined() {
    for key in [&P256, &ED25519] {
        for length in [0, 63, 65, 128] {
            let draft = Draft::new(key.alg, &w(key.kid), &common(PERMIT_ID), &permit()).unwrap();
            let refused = draft.sign(&vec![1; length]).err();
            assert_eq!(refused, Some(Refusal::Signature), "{length}");
        }
    }
}

fn entry(kid: &str, key: &TestKey) -> Key {
    let (iss, cell) = (w(ISSUER), w(CELL));
    Key::new::<Permit>(w(kid), key.alg, iss, cell, Env::Live, &unhex(key.public)).unwrap()
}

// Verifies: PRF-001. A name means one key, and a key has one name, one type and one part.
// Verifies: SCR-030.
#[test]
fn two_entries_never_share_a_name_or_a_key() {
    let refused = |keys| Keys::new(keys).err();
    assert_eq!(refused(vec![entry("a", &P256), entry("b", &ED25519)]), None);
    let one_name = vec![entry("a", &P256), entry("a", &ED25519)];
    assert_eq!(refused(one_name), Some(Refusal::Key));
    let one_key = vec![entry("a", &P256), entry("b", &P256)];
    assert_eq!(refused(one_key), Some(Refusal::Key));
    let two_types = vec![entry("a", &P256), P256.entry::<Instruction>(ISSUER, CELL)];
    assert_eq!(refused(two_types), Some(Refusal::Key));
}

// Verifies: PRF-014. Two signatures count as two only if the keys differ, whatever their names are
// and in whatever set of keys they stand.
#[test]
fn one_key_with_two_names_does_not_sign_twice() {
    let cell = w(CELL);
    let named = |kid: &str, key: &TestKey| {
        let draft = Draft::new(key.alg, &w(kid), &common(PERMIT_ID), &permit()).unwrap();
        let signature = key.sign(draft.bytes());
        draft.sign(&signature).unwrap()
    };
    let first = Keys::new(vec![entry("a", &P256)]).unwrap();
    let checked: Statement<Checked<Permit>> = Permit::judge(
        named("a", &P256),
        None,
        &expected(&cell),
        &first,
        Register::First,
    )
    .unwrap();
    let again = Keys::new(vec![entry("b", &P256)]).unwrap();
    let refused = checked.also_signed(&named("b", &P256), &again).err();
    assert_eq!(refused, Some(Refusal::Repeated));
    let other = Keys::new(vec![entry("a", &OTHER_P256)]).unwrap();
    let second = checked.also_signed(&named("a", &OTHER_P256), &other);
    assert!(second.is_ok());
}

// Verifies: PRF-001. The register of keys is asked for the environment as well.
#[test]
fn a_key_of_the_test_does_not_sign_beside_a_live_one() {
    let cell = w(CELL);
    let nobody = "technical-user-1";
    let made = |key: &TestKey| {
        let common = proofs::Common {
            iss: w(nobody),
            ..common(PERMIT_ID)
        };
        key.make(&common, &permit())
    };
    let key = |key: &TestKey, env| {
        let public = unhex(key.public);
        let key = Key::new::<Permit>(w(key.kid), key.alg, w(nobody), w(CELL), env, &public);
        Keys::new(vec![key.unwrap()]).unwrap()
    };
    let expected = proofs::Expected {
        issuer: nobody,
        ..expected(&cell)
    };
    let keys = key(&P256, Env::Live);
    let first = Permit::judge(made(&P256), None, &expected, &keys, Register::First).unwrap();
    let second = |env| {
        first
            .also_signed(&made(&ED25519), &key(&ED25519, env))
            .err()
    };
    assert_eq!(second(Env::Live), None);
    assert_eq!(second(Env::Test), Some(Refusal::Environment));
}

// Verifies: PRF-001. The second key belongs to the cell of the statement as well.
#[test]
fn a_key_of_another_cell_does_not_sign_beside_one_of_this_cell() {
    let cell = w(CELL);
    let nobody = "technical-user-1";
    let made = |key: &TestKey| {
        let common = proofs::Common {
            iss: w(nobody),
            ..common(PERMIT_ID)
        };
        key.make(&common, &permit())
    };
    let key = |key: &TestKey, cell: &str| {
        let public = unhex(key.public);
        let name = w(key.kid);
        Key::new::<Permit>(name, key.alg, w(nobody), w(cell), Env::Live, &public).unwrap()
    };
    let expected = proofs::Expected {
        issuer: nobody,
        ..expected(&cell)
    };
    let keys = Keys::new(vec![key(&P256, CELL)]).unwrap();
    let first = Permit::judge(made(&P256), None, &expected, &keys, Register::First).unwrap();
    let second = |cell: &str| {
        let keys = Keys::new(vec![key(&ED25519, cell)]).unwrap();
        first.also_signed(&made(&ED25519), &keys).err()
    };
    assert_eq!(second(CELL), None);
    assert_eq!(second(OTHER_CELL), Some(Refusal::Cell));
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(11), failure_persistence: None, ..ProptestConfig::default()
    })]

    // Verifies: PRF-001. Whatever is signed, the statement that leaves has the low value of `s`,
    // and every other text of it is refused.
    #[test]
    fn a_made_statement_has_one_text(minor_units in 1_u64..1_000_000_000) {
        let body = Permit { amount: Amount::new(minor_units).unwrap(), ..permit() };
        let made = P256.make(&common(PERMIT_ID), &body);
        let (signed, letters) = made.as_str().rsplit_once('.').unwrap();
        let signature: [u8; 64] = support::unbase64url_bytes(letters).try_into().unwrap();
        prop_assert_eq!(with_s(signature, false), signature);
        let high = base64url(&with_s(signature, true));
        let keys = P256.keys::<Permit>();
        let refused = accept::<Permit>(&format!("{signed}.{high}"), &keys).err();
        prop_assert_eq!(refused, Some(Refusal::Signature));
    }
}

// Verifies: SCR-021. The key is the one the statement names, and its method is the registered one.
#[test]
fn an_unknown_key_name_or_another_method_is_refused() {
    let cell = w(CELL);
    let draft = Draft::new(P256.alg, &w("a"), &common(PERMIT_ID), &permit()).unwrap();
    let signature = P256.sign(draft.bytes());
    let signed = draft.sign(&signature).unwrap();
    let judged = |entry: Key| {
        let keys = Keys::new(vec![entry]).unwrap();
        let expected = expected(&cell);
        Permit::judge(signed.clone(), None, &expected, &keys, Register::First).map(|_| ())
    };
    assert_eq!(judged(entry("a", &P256)), Ok(()));
    assert_eq!(judged(entry("b", &P256)), Err(Refusal::Key));
    assert_eq!(judged(entry("a", &ED25519)), Err(Refusal::Key));
}
