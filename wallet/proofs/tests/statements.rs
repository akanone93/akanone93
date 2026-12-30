// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Making and checking statements: what is refused, and in which order.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use proofs::{
    Amount, Checked, Common, Connector, Env, Expected, Instant, Instruction, Key, Keys, Permit,
    Refusal, Statement, Tolerance,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::{
    AUDIENCE, CELL, ED25519, ENDS, ISSUER, Judged as _, MADE, OTHER_CELL, P256, PERMIT_ID,
    Register, STRANGER, TestKey, accept, common, expected, permit, right, w,
};

fn judge(text: &str, expected: &Expected<'_>, keys: &Keys, register: Register) -> Option<Refusal> {
    let text = Statement::received(text.to_owned());
    Permit::judge(text, None, expected, keys, register).err()
}

// Verifies: PRF-001. One fault after the other is taken away, and each time the next check in the
// order of the contract refuses.
#[test]
fn the_checks_run_in_the_order_of_the_contract() {
    let (cell, other_cell) = (w(CELL), w(OTHER_CELL));
    let none = Keys::default();
    let foreign = Keys::new(vec![
        Key::new::<Permit>(
            w(P256.kid),
            P256.alg,
            w(ISSUER),
            w(CELL),
            Env::Live,
            &support::unhex(STRANGER_POINT),
        )
        .unwrap(),
    ])
    .unwrap();
    let keys = P256.keys::<Permit>();
    let payload = support::unbase64url(right(&P256).split('.').nth(1).unwrap());
    let unknown = payload.replace(r#""to_hash""#, r#""to_hush""#);
    let long = P256.sign_raw(&P256.header("wallet-root"), &"x".repeat(9000));
    let loose = P256.sign_raw(&P256.header("wallet-root"), &payload.replace(':', ": "));
    let typ = P256.sign_raw(&P256.header("wallet-root"), &unknown);
    let text = P256.sign_raw(&P256.header("wallet-permit"), &unknown);
    let mut expected = Expected {
        issuer: "somebody",
        audience: "nobody",
        cell: &other_cell,
        env: Env::Test,
        now: w(ENDS),
        tolerance: Tolerance::default(),
    };
    let step = |text: &str, expected: &Expected<'_>, keys, register, refusal| {
        assert_eq!(judge(text, expected, keys, register), Some(refusal));
    };
    step(&long, &expected, &none, Register::SameBytes, Refusal::Size);
    step(&loose, &expected, &none, Register::SameBytes, Refusal::Form);
    step(&typ, &expected, &none, Register::SameBytes, Refusal::Type);
    step(
        &text,
        &expected,
        &none,
        Register::SameBytes,
        Refusal::Issuer,
    );
    expected.issuer = ISSUER;
    step(&text, &expected, &none, Register::SameBytes, Refusal::Key);
    step(
        &text,
        &expected,
        &foreign,
        Register::SameBytes,
        Refusal::Signature,
    );
    step(
        &text,
        &expected,
        &keys,
        Register::SameBytes,
        Refusal::Audience,
    );
    expected.audience = AUDIENCE;
    step(&text, &expected, &keys, Register::SameBytes, Refusal::Cell);
    expected.cell = &cell;
    step(
        &text,
        &expected,
        &keys,
        Register::SameBytes,
        Refusal::Environment,
    );
    expected.env = Env::Live;
    step(&text, &expected, &keys, Register::SameBytes, Refusal::Time);
    expected.now = w(MADE);
    step(
        &text,
        &expected,
        &keys,
        Register::SameBytes,
        Refusal::Repeated,
    );
    step(&text, &expected, &keys, Register::Silent, Refusal::Unsure);
    step(&text, &expected, &keys, Register::First, Refusal::Content);
    assert_eq!(
        judge(&right(&P256), &expected, &keys, Register::First),
        None
    );
}

/// The public key of RFC 6979 A.2.5 with the other sign: a point of the curve, of nobody.
const STRANGER_POINT: &str = "0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6\
                              86fc01eef74743675be51616a9d7439b0d0e4df4d28160ae885c3d6b2bb9dd66";

// Verifies: PRF-001. The register is asked only for a statement that is right otherwise, so that
// nobody can use up the ID of a right one with a wrong one.
#[test]
fn a_wrong_statement_does_not_reach_the_register() {
    let cell = w(CELL);
    let keys = P256.keys::<Permit>();
    let mut asked = 0;
    for (audience, times) in [("nobody", 0), (AUDIENCE, 1)] {
        let expected = Expected {
            audience,
            ..expected(&cell)
        };
        let result =
            P256.make(&common(PERMIT_ID), &permit())
                .check::<Permit>(&expected, &keys, |entry| {
                    assert_eq!(entry.name().jti.as_str(), PERMIT_ID);
                    asked = 1;
                    entry.entered()
                });
        assert_eq!((result.is_ok(), asked), (times == 1, times));
    }
}

// Verifies: PRF-001.
// Example: PRF-001/a.
#[test]
fn a_permit_of_another_cell_is_refused_because_of_the_cell() {
    let bank_b = w(OTHER_CELL);
    let text = right(&P256);
    let keys = P256.keys::<Permit>();
    let expected = Expected {
        cell: &bank_b,
        ..expected(&bank_b)
    };
    let refused = Statement::received(text)
        .verify::<Permit>(&expected, &keys)
        .err();
    assert_eq!(refused, Some(Refusal::Cell));
}

/// An issuer that is no part of a cell, so that nothing in its name says where it belongs.
const NOBODYS: &str = "technical-user-1";

// Verifies: PRF-001. Statement, key and receiver each belong to one cell and one environment. One
// that differs is enough for a refusal, whichever of the three it is.
#[test]
fn statement_key_and_receiver_belong_to_one_cell_and_environment() {
    let cells = [CELL, OTHER_CELL].map(w::<proofs::CellId>);
    let environments = [Env::Live, Env::Test];
    for [stated, registered, own] in [[0, 0, 0], [0, 1, 0], [1, 0, 0], [0, 0, 1], [1, 1, 0]] {
        let judged = |cell: [usize; 3], env: [usize; 3]| {
            let common = Common {
                iss: w(NOBODYS),
                cell: cells[cell[0]].clone(),
                env: environments[env[0]],
                ..common(PERMIT_ID)
            };
            let key = Key::new::<Permit>(
                w(P256.kid),
                P256.alg,
                w(NOBODYS),
                cells[cell[1]].clone(),
                environments[env[1]],
                &support::unhex(P256.public),
            );
            let expected = Expected {
                issuer: NOBODYS,
                env: environments[env[2]],
                ..expected(&cells[cell[2]])
            };
            let made = P256.make(&common, &permit());
            let keys = Keys::new(vec![key.unwrap()]).unwrap();
            judge(made.as_str(), &expected, &keys, Register::First)
        };
        let same = stated == own && registered == own;
        let places = [stated, registered, own];
        assert_eq!(judged(places, [0; 3]), (!same).then_some(Refusal::Cell));
        let refusal = (!same).then_some(Refusal::Environment);
        assert_eq!(judged([0; 3], places), refusal);
    }
}

// Verifies: PRF-003.
// Example: PRF-003/a.
#[test]
fn another_order_of_the_members_is_refused_although_the_signature_fits() {
    let payload = support::unbase64url(right(&P256).split('.').nth(1).unwrap());
    let members: Vec<&str> = payload.trim_matches(['{', '}']).splitn(2, ',').collect();
    let [first, rest] = members[..] else {
        panic!("too few members")
    };
    let header = P256.header("wallet-permit");
    let keys = P256.keys::<Permit>();
    let same = P256.sign_raw(&header, &format!("{{{first},{rest}}}"));
    let other = P256.sign_raw(&header, &format!("{{{rest},{first}}}"));
    assert_eq!(accept::<Permit>(&same, &keys).err(), None);
    assert_eq!(accept::<Permit>(&other, &keys).err(), Some(Refusal::Form));
}

/// For every place of the text: every other printable character, the character left out, and the
/// character twice.
fn change_every_byte(key: &TestKey) {
    let text = right(key);
    let keys = key.keys::<Permit>();
    assert!(accept::<Permit>(&text, &keys).is_ok());
    for (place, right) in text.char_indices() {
        let (before, after) = text.split_at(place);
        let after = after.get(1..).unwrap();
        let mut others: Vec<String> = ('!'..='~')
            .filter(|other| *other != right)
            .map(String::from)
            .collect();
        others.extend([String::new(), format!("{right}{right}")]);
        for other in others {
            let changed = format!("{before}{other}{after}");
            assert!(
                accept::<Permit>(&changed, &keys).is_err(),
                "{place} {other}"
            );
        }
    }
}

// Verifies: PRF-001.
#[test]
fn every_changed_byte_is_refused_with_es256() {
    change_every_byte(&P256);
}

// Verifies: PRF-001.
#[test]
fn every_changed_byte_is_refused_with_ed25519() {
    change_every_byte(&ED25519);
}

// Verifies: PRF-001, PRF-014.
#[test]
fn a_header_with_another_method_key_or_member_is_refused() {
    let keys = P256.keys::<Permit>();
    let payload = support::unbase64url(right(&P256).split('.').nth(1).unwrap());
    let header = P256.header("wallet-permit");
    let cases = [
        (header.replace("ES256", "none"), Refusal::Form),
        (header.replace("ES256", "HS256"), Refusal::Form),
        (header.replace("ES256", "EdDSA"), Refusal::Key),
        (
            header.replace("test-only-p256", "test-only-p257"),
            Refusal::Key,
        ),
        (
            header.replace(r#""typ""#, r#""jku":"x","typ""#),
            Refusal::Form,
        ),
        (header.replace(r#""alg":"ES256","#, ""), Refusal::Form),
        (header.replace("wallet-permit", "JWT"), Refusal::Type),
    ];
    for (header, refusal) in cases {
        let text = P256.sign_raw(&header, &payload);
        assert_eq!(
            accept::<Permit>(&text, &keys).err(),
            Some(refusal),
            "{header}"
        );
    }
}

// Verifies: PRF-001.
#[test]
fn a_key_signs_one_type_for_one_part() {
    let text = right(&P256);
    let other_type = P256.keys::<Instruction>();
    assert_eq!(
        accept::<Permit>(&text, &other_type).err(),
        Some(Refusal::Key)
    );
    let other_part = Keys::new(vec![P256.entry::<Permit>("somebody", CELL)]).unwrap();
    assert_eq!(
        accept::<Permit>(&text, &other_part).err(),
        Some(Refusal::Key)
    );
    assert_eq!(
        accept::<Instruction>(&text, &P256.keys::<Instruction>()).err(),
        Some(Refusal::Type)
    );
}

// Verifies: PRF-001.
#[test]
fn a_statement_counts_from_its_start_to_just_before_its_end() {
    let keys = P256.keys::<Permit>();
    let (cell, text) = (w(CELL), right(&P256));
    for (now, refusal) in [
        ("2026-12-22T09:15:04.119Z", Some(Refusal::Time)),
        (MADE, None),
        ("2026-12-23T09:15:04.119Z", None),
        (ENDS, Some(Refusal::Time)),
    ] {
        let expected = Expected {
            now: w(now),
            ..expected(&cell)
        };
        assert_eq!(
            judge(&text, &expected, &keys, Register::First),
            refusal,
            "{now}"
        );
    }
}

// Verifies: PRF-001. The tolerance is zero unless the receiver says otherwise, and it never makes a
// statement live longer.
#[test]
fn a_tolerance_counts_for_a_start_in_the_future_only() {
    let keys = P256.keys::<Permit>();
    let (cell, text) = (w(CELL), right(&P256));
    let judged = |now, tolerance| {
        let expected = Expected {
            now: w(now),
            tolerance: Tolerance::from_millis(tolerance).unwrap(),
            ..expected(&cell)
        };
        judge(&text, &expected, &keys, Register::First)
    };
    let early = "2026-12-22T09:15:03.120Z";
    assert_eq!(judged(early, 0), Some(Refusal::Time));
    assert_eq!(judged(early, 999), Some(Refusal::Time));
    assert_eq!(judged(early, 1000), None);
    assert_eq!(judged(MADE, 1000), None);
    assert_eq!(judged(ENDS, 5000), Some(Refusal::Time));
    assert_eq!(
        expected(&cell).tolerance,
        Tolerance::from_millis(0).unwrap()
    );
    assert_eq!(Tolerance::from_millis(5001).err(), Some(Refusal::Time));
}

// Verifies: PRF-014.
#[test]
fn a_second_signature_by_another_method_is_checked_like_the_first() {
    let cell = w(CELL);
    let both = Keys::new(vec![
        P256.entry::<Permit>(ISSUER, CELL),
        ED25519.entry::<Permit>(ISSUER, CELL),
    ])
    .unwrap();
    let first: Statement<Checked<Permit>> = P256
        .make(&common(PERMIT_ID), &permit())
        .check(&expected(&cell), &both, proofs::RegisterEntry::entered)
        .unwrap();
    let second = ED25519.make(&common(PERMIT_ID), &permit());
    let key = first.also_signed(&second, &both).unwrap();
    assert_eq!(key.kid().as_str(), ED25519.kid);
    let refused = |second, keys: &Keys| first.also_signed(&second, keys).err();
    let again = P256.make(&common(PERMIT_ID), &permit());
    assert_eq!(refused(again, &both), Some(Refusal::Repeated));
    let other = Permit {
        amount: Amount::new(1).unwrap(),
        ..permit()
    };
    let other = ED25519.make(&common(PERMIT_ID), &other);
    assert_eq!(refused(other, &both), Some(Refusal::Content));
    assert_eq!(
        refused(second.clone(), &P256.keys::<Permit>()),
        Some(Refusal::Key)
    );
    let stranger = STRANGER.make(&common(PERMIT_ID), &permit());
    let signature = stranger.as_str().rsplit('.').next().unwrap().to_owned();
    let (signed, _) = second.as_str().rsplit_once('.').unwrap();
    let forged = Statement::received(format!("{signed}.{signature}"));
    assert_eq!(refused(forged, &both), Some(Refusal::Signature));
}

// Verifies: PRF-001.
#[test]
fn the_hash_names_the_complete_statement() {
    let cell = w(CELL);
    let made = P256.make(&common(PERMIT_ID), &permit());
    let text = made.as_str().to_owned();
    let checked = made
        .check::<Permit>(
            &expected(&cell),
            &P256.keys::<Permit>(),
            proofs::RegisterEntry::entered,
        )
        .unwrap();
    assert_eq!(checked.as_str(), text);
    assert_eq!(checked.hash(), proofs::Hash::of(text.as_bytes()));
}

fn any_word() -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 1..12).prop_map(|word| word.into_iter().collect())
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(5), failure_persistence: None, ..ProptestConfig::default()
    })]

    // Verifies: PRF-001, PRF-003.
    #[test]
    fn whatever_is_made_is_accepted_unchanged(
        (key, op, to) in (any_word(), any_word(), any_word()),
        amount in 1_u64..=9_223_372_036_854_775_807,
        life in 1_u64..=7_776_000_000,
        now in any::<prop::sample::Index>(),
    ) {
        let start: Instant = w(MADE);
        let at = |after| Instant::from_millis(start.as_millis().saturating_add(after)).unwrap();
        let common = Common { exp: at(life), ..common(PERMIT_ID) };
        let body = Permit {
            request_key: w(&key),
            op: Some(w(&op)),
            to_hash: proofs::Hash::of(to.as_bytes()),
            amount: Amount::new(amount).unwrap(),
            ..permit()
        };
        let made = ED25519.make(&common, &body);
        let now = u64::try_from(now.index(usize::try_from(life).unwrap())).unwrap();
        let cell = w(CELL);
        let expected = Expected { now: at(now), ..expected(&cell) };
        let checked =
            made.check::<Permit>(&expected, &ED25519.keys::<Permit>(), proofs::RegisterEntry::entered).unwrap();
        prop_assert!(*checked.common() == common && *checked.body() == body);
    }

    // Verifies: PRF-001. Text from an attacker without a key is refused, whatever it is.
    #[test]
    fn text_without_a_known_key_is_refused(text in "[ -~]{0,200}") {
        prop_assert!(accept::<Permit>(&text, &P256.keys::<Permit>()).is_err());
        prop_assert!(accept::<Connector>(&text, &P256.keys::<Connector>()).is_err());
    }
}
