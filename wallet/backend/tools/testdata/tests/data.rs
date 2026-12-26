// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Same bytes, every form of name, unused numbers, seed and time of a failure.

#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use std::collections::BTreeSet;

use testdata::{Profile, Rng, Run, SCRIPTS, person_name, phone, write};

fn data(seed: u64) -> String {
    let mut out = Vec::new();
    write(&mut out, seed, Profile::Rd0).unwrap();
    String::from_utf8(out).unwrap()
}

/// FNV-1a, to hold the bytes without keeping the file.
fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

// Verifies: VER-020.
// Example: VER-020/a.
#[test]
fn version_seed_and_profile_give_fixed_bytes() {
    let first = data(7);
    assert_eq!(first, data(7));
    assert_ne!(first, data(8));
    assert_eq!(
        digest(&first),
        2_403_483_817_738_504_758,
        "the bytes changed: raise VERSION"
    );
    assert_eq!(first.lines().count(), 1 + 200 + 5 + 5 + 2);
}

// Verifies: VER-022.
#[test]
fn the_names_have_every_script_and_stay_in_their_bounds() {
    let mut rng = Rng::new(3);
    let names: Vec<String> = (0..2000).map(|i| person_name(&mut rng, i)).collect();
    for name in &names {
        let length = name.chars().count();
        assert!((2..=200).contains(&length), "{name}");
        assert!((1..=6).contains(&name.split(' ').count()), "{name}");
    }
    for script in &SCRIPTS {
        let used = |n: &String| script.parts.iter().any(|p| n.contains(p));
        assert!(names.iter().take(200).any(used), "{}", script.name);
    }
    assert_eq!(names.get(6).unwrap().chars().count(), 2);
    assert_eq!(names.get(7).unwrap().chars().count(), 200);
    for mark in ['\'', '-', '\u{308}'] {
        assert!(names.iter().any(|n| n.contains(mark)), "{mark:?}");
    }
}

// Verifies: VER-021.
#[test]
fn every_phone_is_of_the_test_country_and_single() {
    let numbers: BTreeSet<String> = (0..100_000).map(|i| phone(7, i)).collect();
    assert_eq!(numbers.len(), 100_000);
    assert!(
        numbers
            .iter()
            .all(|n| n.starts_with("+9995") && n.len() == 13)
    );
}

// Verifies: VER-032.
// Example: VER-032/a.
#[test]
fn a_run_is_repeated_from_seed_and_time() {
    let run = Run::read(Some("4711"), Some("5")).unwrap();
    assert_eq!(run.line(), "WALLET_SEED=4711 WALLET_SIM_TIME=5");
    assert_eq!(run, Run::read(Some("4711"), Some("5")).unwrap());
    assert!(Run::read(Some("x"), None).is_err());
}
