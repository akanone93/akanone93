// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Entity IDs, references and numbers: round trips and refusals.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use kit_class::Purpose;
use kit_ids::{
    Clock, ContainerId, FixedClock, IdError, Instant, MovementId, MovementReference, PartyId,
    PayerCode, Random, RandomToken, SeededRandom, ShortNumber, StaffKeyListId, SystemClock,
    SystemRandom, WalletNumber,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

struct Reading;

impl Purpose for Reading {
    fn name(&self) -> &'static str {
        "test"
    }
}

const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn clock() -> FixedClock {
    FixedClock::new(Instant::parse("2026-12-22T09:15:04.120Z").unwrap())
}

// Verifies: ARC-053.
#[test]
fn a_wrong_prefix_length_or_character_is_refused() {
    let id = PartyId::new(&clock(), &SeededRandom::new(1)).to_string();
    assert!(id.starts_with("pty_") && id.len() == 30);
    let bad = [
        id.replacen("pty", "mov", 1),
        id.replacen('_', "-", 1),
        id[..29].to_owned(),
        format!("{id}0"),
        id.to_ascii_uppercase(),
        format!("pty_{}", id[4..].to_ascii_uppercase()),
        format!("pty_{}i", &id[4..29]),
        format!("pty_8{}", &id[5..]),
        format!("pty_{}", "0".repeat(26)),
        format!("{id} "),
        String::new(),
        "pty_é".to_owned(),
    ];
    for text in bad {
        assert_eq!(PartyId::parse(&text), Err(IdError::Malformed), "{text}");
    }
    assert!(MovementId::parse(&id).is_err());
}

// Verifies: ARC-053.
#[test]
fn an_id_is_built_from_its_bytes_only_if_its_text_would_be_read() {
    let id = PartyId::new(&clock(), &SeededRandom::new(1));
    let bytes = id.to_bytes();
    assert_eq!(PartyId::from_bytes(bytes), Ok(id));
    let mut other_version = bytes;
    other_version[6] = 0x40 | (bytes[6] & 0x0F);
    let mut other_variant = bytes;
    other_variant[8] = 0xC0 | (bytes[8] & 0x3F);
    for wrong in [other_version, other_variant, [0; 16], [0xFF; 16]] {
        assert_eq!(PartyId::from_bytes(wrong), Err(IdError::Malformed));
    }
}

// Verifies: ARC-053.
#[test]
fn the_debug_text_of_an_id_is_the_id() {
    let id = PartyId::new(&clock(), &SeededRandom::new(1));
    assert_eq!(format!("{id:?}"), id.to_string());
}

// Verifies: ARC-053.
#[test]
fn ids_of_staff_key_lists_and_containers_have_their_prefix() {
    let (clock, random) = (clock(), SeededRandom::new(1));
    let list = StaffKeyListId::new(&clock, &random).to_string();
    let container = ContainerId::new(&clock, &random).to_string();
    assert!(list.starts_with("skl_") && container.starts_with("ctr_"));
    assert!(StaffKeyListId::parse(&container).is_err());
}

// Verifies: VER-030.
#[test]
fn ids_follow_only_the_given_clock_and_random_source() {
    let make = || PartyId::new(&clock(), &SeededRandom::new(7));
    assert_eq!(make(), make());
    let early = FixedClock::new(Instant::from_unix_millis(1_000).unwrap());
    assert!(PartyId::new(&early, &SeededRandom::new(9)) < make());
    early.set(Instant::from_unix_millis(5_000).unwrap());
    assert_eq!(early.now().unix_millis(), 5_000);
}

// Verifies: VER-030.
#[test]
fn the_system_sources_give_time_and_differing_bytes() {
    assert!(SystemClock.now().unix_millis() > 0);
    let (mut a, mut b) = ([0_u8; 40], [0_u8; 40]);
    SystemRandom.fill(&mut a);
    SystemRandom.fill(&mut b);
    assert_ne!(a, b);
    assert_ne!(a[28..], [0_u8; 12]);
}

// Verifies: ARC-054.
#[test]
fn the_check_character_is_the_one_of_the_document() {
    let example = MovementReference::parse("K7QM-4T2X-9PW").unwrap();
    assert_eq!(example.to_string(), "K7QM-4T2X-9PW");
    for other in ALPHABET.chars().filter(|c| *c != 'W') {
        let text = format!("K7QM-4T2X-9P{other}");
        assert_eq!(MovementReference::parse(&text), Err(IdError::Mistyped));
    }
}

// Verifies: ARC-054.
#[test]
fn a_reference_is_shown_in_groups_and_read_in_either_case() {
    let reference = MovementReference::new(&SeededRandom::new(3));
    let shown = reference.to_string();
    assert_eq!((shown.len(), &shown[4..5], &shown[9..10]), (13, "-", "-"));
    for text in [
        shown.clone(),
        shown.replace('-', ""),
        shown.to_ascii_lowercase(),
    ] {
        assert_eq!(MovementReference::parse(&text), Ok(reference));
    }
    for text in [
        "",
        "-",
        &shown[..12],
        &format!("-{shown}"),
        &shown.replace('-', " "),
    ] {
        assert_eq!(MovementReference::parse(text), Err(IdError::Mistyped));
    }
}

#[test]
fn wallet_numbers_follow_the_documented_example_and_refuse_other_forms() {
    let example = WalletNumber::parse("4719 3058 2684").unwrap();
    assert_eq!(example.reveal_for(&Reading), "471930582684");
    assert_eq!(format!("{example:?}"), "WalletNumber(..)");
    for text in [
        "4719 30582684",
        "04719305826",
        "471930582684 ",
        "47193058268a",
    ] {
        assert_eq!(WalletNumber::parse(text), Err(IdError::Malformed), "{text}");
    }
    assert_eq!(WalletNumber::parse("471930582685"), Err(IdError::Mistyped));
}

#[test]
fn a_short_number_never_begins_with_zero() {
    // A zero in front never changes the check digit, so it would name another till.
    for seed in 0..200 {
        let number = ShortNumber::new(&SeededRandom::new(seed), 6).unwrap();
        assert!(!number.digits().starts_with('0'));
        let longer = format!("0{}", number.digits());
        assert_eq!(ShortNumber::parse(&longer), Err(IdError::Malformed));
    }
}

#[test]
fn lengths_outside_the_forms_are_refused() {
    let random = SeededRandom::new(1);
    for length in [0, 5, 10] {
        assert_eq!(ShortNumber::new(&random, length), Err(IdError::Length));
    }
    for length in [0, 5, 11] {
        assert!(PayerCode::new(&random, length).is_err());
    }
    assert!(PayerCode::parse("12345").is_err() && PayerCode::parse("12345a").is_err());
    let code = PayerCode::new(&random, 6).unwrap();
    assert_eq!(
        PayerCode::parse(code.reveal_for(&Reading))
            .unwrap()
            .reveal_for(&Reading),
        code.reveal_for(&Reading)
    );
    assert_eq!(format!("{code:?}"), "PayerCode(..)");
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(7),
        failure_persistence: None,
        ..Config::default()
    })]

    // Verifies: ARC-053.
    #[test]
    fn ids_round_trip(seed: u64, millis in 0_i64..4_000_000_000_000) {
        let at = FixedClock::new(Instant::from_unix_millis(millis).unwrap());
        let id = MovementId::new(&at, &SeededRandom::new(seed));
        prop_assert_eq!(MovementId::parse(&id.to_string()), Ok(id));
        prop_assert_eq!(MovementId::from_bytes(id.to_bytes()), Ok(id));
    }

    // Verifies: ARC-053.
    #[test]
    fn bytes_become_an_id_exactly_if_its_text_does(mut bytes: [u8; 16], fit: bool) {
        if fit {
            bytes[6] = 0x70 | (bytes[6] & 0x0F);
            bytes[8] = 0x80 | (bytes[8] & 0x3F);
        }
        let read = PartyId::from_bytes(bytes);
        prop_assert!(read.is_ok() || !fit);
        if let Ok(id) = read {
            prop_assert_eq!(id.to_bytes(), bytes);
            prop_assert_eq!(PartyId::parse(&id.to_string()), Ok(id));
        }
    }

    // Verifies: ARC-053, ARC-054.
    #[test]
    fn arbitrary_text_never_breaks_a_reader(text in ".{0,80}") {
        let _ = (PartyId::parse(&text), MovementReference::parse(&text), WalletNumber::parse(&text));
        let _ = (ShortNumber::parse(&text), RandomToken::parse(&text), Instant::parse(&text));
    }

    // Verifies: ARC-054.
    #[test]
    fn one_wrong_character_or_a_swap_is_mistyped(
        seed: u64, place in 0_usize..11, other in 0_usize..32, second in 0_usize..11,
    ) {
        let reference = MovementReference::new(&SeededRandom::new(seed));
        let text: Vec<char> = reference.to_string().chars().filter(|c| *c != '-').collect();
        let read = |c: &[char]| MovementReference::parse(&c.iter().collect::<String>());
        prop_assert_eq!(read(&text), Ok(reference));
        let mut wrong = text.clone();
        wrong[place] = ALPHABET.chars().nth(other).unwrap();
        if wrong != text {
            prop_assert_eq!(read(&wrong), Err(IdError::Mistyped));
        }
        let mut swapped = text.clone();
        swapped.swap(place, second);
        if swapped != text {
            prop_assert_eq!(read(&swapped), Err(IdError::Mistyped));
        }
    }

    // Verifies: ARC-054.
    #[test]
    fn every_wrong_character_and_every_neighbour_swap_is_mistyped(seed: u64) {
        let reference = MovementReference::new(&SeededRandom::new(seed));
        let text: Vec<char> = reference.to_string().chars().filter(|c| *c != '-').collect();
        let read = |c: &[char]| MovementReference::parse(&c.iter().collect::<String>());
        prop_assert_eq!(text.len(), 11);
        for place in 0..text.len() {
            for wrong_character in ALPHABET.chars().filter(|c| *c != text[place]) {
                let mut wrong = text.clone();
                wrong[place] = wrong_character;
                prop_assert_eq!(read(&wrong), Err(IdError::Mistyped), "place {}", place);
            }
        }
        for left in 0..text.len() - 1 {
            let mut swapped = text.clone();
            swapped.swap(left, left + 1);
            if swapped != text {
                prop_assert_eq!(read(&swapped), Err(IdError::Mistyped), "places from {}", left);
            }
        }
    }

    #[test]
    fn a_changed_or_swapped_digit_is_found(
        seed: u64, length in 6_usize..=9, place in 0_usize..12, other in 0_u8..10,
    ) {
        let random = SeededRandom::new(seed);
        let wallet = WalletNumber::new(&random);
        let short = ShortNumber::new(&random, length).unwrap();
        prop_assert_eq!(WalletNumber::parse(wallet.reveal_for(&Reading)), Ok(wallet.clone()));
        prop_assert_eq!(ShortNumber::parse(short.digits()), Ok(short.clone()));
        for (text, is_wallet) in [(wallet.reveal_for(&Reading), true), (short.digits(), false)] {
            let at = place % text.len();
            let mut wrong = text.as_bytes().to_vec();
            wrong[at] = b'0' + other;
            let mut swapped = text.as_bytes().to_vec();
            let left = place % (text.len() - 1);
            swapped.swap(left, left + 1);
            for changed in [wrong, swapped] {
                if changed != text.as_bytes() {
                    let changed = String::from_utf8(changed).unwrap();
                    let refused = if is_wallet {
                        WalletNumber::parse(&changed).is_err()
                    } else {
                        ShortNumber::parse(&changed).is_err()
                    };
                    prop_assert!(refused, "{}", changed);
                }
            }
        }
    }

    #[test]
    fn tokens_round_trip(seed: u64) {
        let token = RandomToken::new(&SeededRandom::new(seed));
        prop_assert_eq!(RandomToken::parse(token.reveal_for(&Reading)), Ok(token));
    }

    #[test]
    fn tokens_that_differ_in_one_character_are_different(
        seed: u64, place in 1_usize..26, other in 0_usize..32,
    ) {
        let token = RandomToken::new(&SeededRandom::new(seed));
        let mut text = token.reveal_for(&Reading).to_owned();
        let character = &ALPHABET[other..=other];
        let same = &text[place..=place] == character;
        text.replace_range(place..=place, character);
        prop_assert_eq!(RandomToken::parse(&text).unwrap() == token, same);
    }
}
