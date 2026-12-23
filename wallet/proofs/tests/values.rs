// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The values of a confirmation: each type has one text form and refuses every other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{Account, Date, Money, Percent, Refusal, RowType, RowValue, Word as _};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::values::{RIGHT, WRONG};
use support::w;

// Verifies: PRF-019.
// Example: PRF-019/a.
#[test]
fn every_type_has_one_form() {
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

// Verifies: PRF-019. The library proves the form NFC only for letters that stand for themselves.
// A name with a combining mark is refused, also where this is its form NFC.
#[test]
fn a_name_with_a_combining_mark_is_refused() {
    for name in ["\u{1eb9}\u{301}", "\u{930}\u{93e}\u{92e}", "\u{b95}\u{bbe}"] {
        assert!(RowValue::read(RowType::Name, name).is_err());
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
