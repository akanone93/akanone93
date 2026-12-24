// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The values of a confirmation: each type has one text form and refuses every other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{Account, Closed as _, Date, Money, Percent, Refusal, RowType, RowValue, Word as _};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::values::{OTHER_FORMS, RIGHT, WRONG};
use support::w;

// Verifies: PRF-019.
// Example: PRF-019/a.
#[test]
fn every_type_has_one_form() {
    for kind in RowType::ALL {
        for list in [RIGHT, WRONG] {
            assert!(
                list.iter().any(|(named, _)| named == kind),
                "{}",
                kind.write()
            );
        }
    }
    for (kind, texts) in RIGHT {
        for text in *texts {
            let value = RowValue::read(*kind, text).unwrap_or_else(|_| panic!("{text}"));
            assert_eq!((value.kind(), value.write()), (*kind, (*text).to_owned()));
        }
    }
    for (kind, texts) in WRONG {
        for text in *texts {
            let read = RowValue::read(*kind, text).err();
            assert_eq!(read, Some(Refusal::Content), "{} {text:?}", kind.write());
        }
    }
}

// Verifies: PRF-019. The limits of names and texts count characters, not bytes.
#[test]
fn names_and_texts_have_a_longest_form() {
    for (kind, most) in [(RowType::Name, 200), (RowType::Text, 140)] {
        let text = |count| "\u{1200}".repeat(count);
        assert!(RowValue::read(kind, &text(most)).is_ok());
        assert!(RowValue::read(kind, &text(most + 1)).is_err());
    }
}

// Verifies: PRF-019. A name that can be written in several ways has one stored form, and every
// other one is refused, so that two parts always compute the same hash of it.
#[test]
fn a_name_has_one_stored_form() {
    for kind in [RowType::Name, RowType::Text] {
        for (name, other) in OTHER_FORMS {
            assert!(RowValue::read(kind, name).is_ok(), "{name:?}");
            assert!(RowValue::read(kind, other).is_err(), "{other:?}");
        }
    }
}

// Verifies: PRF-019. A character that is not assigned can get a second form in a later version of
// Unicode, so it stays refused.
#[test]
fn a_character_that_is_not_assigned_is_refused() {
    for letter in [
        '\u{378}',
        '\u{530}',
        '\u{590}',
        '\u{984}',
        '\u{b84}',
        '\u{10c6}',
        '\u{137d}',
        '\u{a7dd}',
        '\u{2fffe}',
    ] {
        let name = format!("Ab{letter}");
        assert!(RowValue::read(RowType::Name, &name).is_err(), "{letter:?}");
    }
}

fn hex_of(text: &[u8]) -> String {
    support::files::hex(proofs::Hash::of(text).as_bytes())
}

// Verifies: PRF-002. The examples that the publisher of SHA-256 gives.
#[test]
fn the_hash_is_sha_256() {
    assert_eq!(
        hex_of(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex_of(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex_of(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

// Verifies: PRF-019. Points are counted whole.
#[test]
fn points_have_no_decimals() {
    let points = Money::new(500, w("XPA")).unwrap();
    assert_eq!(points.write(), "500 XPA");
    for metal in ["XPD", "XPT"] {
        assert!(Money::new(500, w(metal)).is_err());
    }
}

// Verifies: PRF-019.
#[test]
fn a_card_shows_its_last_four_digits_only() {
    assert_eq!(
        Account::card(&w("4821")).unwrap().write(),
        "\u{2022}\u{2022}\u{2022}\u{2022} 4821"
    );
    for wrong in ["482", "48215", "482A"] {
        assert!(Account::card(&w(wrong)).is_err());
    }
}

// Verifies: PRF-019. A currency without known decimals cannot be shown.
#[test]
fn an_unknown_currency_makes_no_money() {
    assert!(Money::new(1, w("QQQ")).is_err());
    assert!(Money::new(u64::MAX, w("ETB")).is_err());
    assert!(proofs::Rate::read("1 USD = 57.250 ETB").is_err());
    assert!(proofs::Rate::read("1 USD = 0 ETB").is_err());
    assert!(proofs::Rate::read("1 USD = 1 USD").is_err());
    assert!(proofs::Rate::read("1 USD = 0.1234567890123 ETB").is_err());
    assert!(proofs::Rate::read("2 USD = 57.25 ETB").is_err());
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(4), failure_persistence: None, ..ProptestConfig::default()
    })]

    // Verifies: PRF-019.
    #[test]
    fn money_comes_back(minor_units in 0..=i64::MAX.unsigned_abs(), currency in "ETB|RWF|KWD") {
        let money = Money::new(minor_units, w(&currency)).unwrap();
        let read = w::<Money>(&money.write());
        prop_assert_eq!(read.minor_units(), minor_units);
        prop_assert!(read == money);
    }

    // Verifies: PRF-019.
    #[test]
    fn percentages_and_dates_come_back(ppm in any::<u32>(), year in 1..=9999_u16, month in 1..=12_u8, day in 1..=28_u8) {
        let percent = Percent::from_ppm(ppm);
        prop_assert_eq!(w::<Percent>(&percent.write()), percent);
        let date = Date::new(year, month, day).unwrap();
        prop_assert!(w::<Date>(&date.write()) == date);
    }

    // Verifies: PRF-019.
    #[test]
    fn an_accepted_text_is_written_back(text in "[0-9A-Z+., ;a-z\u{2022}-]{0,16}") {
        for (kind, _) in RIGHT {
            if let Ok(value) = RowValue::read(*kind, &text) {
                prop_assert_eq!(value.write(), text.clone());
            }
        }
    }
}
