// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The values of a confirmation: each type has one text form and refuses every other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{Account, Date, Money, Percent, Refusal, RowType, RowValue, Word as _};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::w;

const RIGHT: &[(RowType, &[&str])] = &[
    (
        RowType::Amount,
        &[
            "1250000.00 ETB",
            "0.00 ETB",
            "0.05 USD",
            "7 RWF",
            "0 JPY",
            "1.234 KWD",
            "0.001 KWD",
            "92233720368547758.07 ETB",
        ],
    ),
    (
        RowType::Account,
        &[
            "471930582684",
            "4T2X9P",
            "CBETETAA 1000123456789",
            "PROVIDER1 +2348012345678",
            "\u{2022}\u{2022}\u{2022}\u{2022} 4821",
        ],
    ),
    (RowType::Phone, &["+251911223344", "+6834002"]),
    (
        RowType::Date,
        &[
            "2026-12-22",
            "2028-02-29",
            "2000-02-29",
            "0001-01-01",
            "9999-12-31",
        ],
    ),
    (RowType::Instant, &["2026-12-22T09:15:04.120Z"]),
    (
        RowType::Schedule,
        &[
            "monthly;12;2027-12-31",
            "once;-;-",
            "once;-;2027-12-31",
            "any;-;2027-12-31",
            "daily;1;-",
            "biweekly;26;-",
        ],
    ),
    (
        RowType::Percent,
        &["1.5", "0", "12", "0.0001", "100", "12.3456", "120.05"],
    ),
    (RowType::Number, &["0", "12"]),
    (
        RowType::Code,
        &[
            "not_checked",
            "a",
            "1_",
            "aaaaaaaaaabbbbbbbbbbccccccccccdddddddddd",
        ],
    ),
    (
        RowType::Name,
        &[
            "Abebe Bikila",
            "\u{12a0}\u{1260}\u{1260} \u{1262}\u{1242}\u{120b}",
            "Zo\u{eb} O\u{2019}Neil",
            "\u{1eb8}l\u{1eb9}",
            "\u{645}\u{62d}\u{645}\u{62f}",
            "\u{674e}\u{5c0f}\u{9f99}",
        ],
    ),
    (RowType::Text, &["salaries-12.csv", "1 USD = 57.25 ETB"]),
];

const WRONG: &[(RowType, &[&str])] = &[
    (
        RowType::Amount,
        &[
            "",
            "1,250.00 ETB",
            "1 250.00 ETB",
            "500 ETB",
            "500.0 ETB",
            "500.000 ETB",
            "050.00 ETB",
            ".50 ETB",
            "50. ETB",
            "5.0.0 ETB",
            "500.00",
            "500.00ETB",
            "500.00  ETB",
            "500.00 etb",
            "500.00 QQQ",
            "500.00 XPA",
            "-5.00 ETB",
            "+5.00 ETB",
            "7.0 RWF",
            "7. RWF",
            "1.23 KWD",
            "92233720368547758.08 ETB",
            "\u{661}.00 ETB",
            "500.00 ETB ",
        ],
    ),
    (
        RowType::Account,
        &[
            "",
            "47-19",
            "4t2x9p",
            "A  B",
            "A B C",
            " A",
            "A ",
            "\u{2022}\u{2022}\u{2022}\u{2022} 482",
            "\u{2022}\u{2022}\u{2022}\u{2022} 48211",
            "\u{2022}\u{2022}\u{2022}\u{2022} A821",
            "\u{2022}\u{2022} 4821",
            "+251911223344",
            "+251911223344 A",
            "**** 4821",
        ],
    ),
    (
        RowType::Phone,
        &[
            "",
            "+",
            "251911223344",
            "0911223344",
            "+0911223344",
            "+251 911223344",
            "+123456",
            "+1234567890123456",
        ],
    ),
    (
        RowType::Date,
        &[
            "2026-2-3",
            "2026-02-29",
            "2100-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "22.12.2026",
            "26-12-22",
            "0000-01-01",
            "10000-01-01",
            "2026-12-22T00:00:00.000Z",
            "+026-12-22",
        ],
    ),
    (
        RowType::Instant,
        &[
            "2026-12-22",
            "2026-12-22T09:15:04Z",
            "2026-12-22T09:15:04.120+00:00",
        ],
    ),
    (
        RowType::Schedule,
        &[
            "monthly",
            "monthly;12",
            "monthly;;",
            "monthly;0;-",
            "monthly;012;-",
            "once;1;-",
            "-;12;-",
            "hourly;1;-",
            "monthly;12;2027-02-30",
            "monthly;12;2027-12-31;",
            "monthly; 12;-",
        ],
    ),
    (
        RowType::Percent,
        &[
            "1.50", "1.", ".5", "01", "1.23456", "-1", "+1", "1,5", "1.5%", "", "429497", "1.5.5",
        ],
    ),
    (
        RowType::Number,
        &["012", "-1", "+1", "1.0", "", "18446744073709551616"],
    ),
    (
        RowType::Code,
        &[
            "",
            "Confirmed",
            "not-checked",
            "not checked",
            "aaaaaaaaaabbbbbbbbbbccccccccccdddddddddde",
        ],
    ),
    (
        RowType::Name,
        &[
            "",
            " ",
            "\u{a0}",
            "A\nB",
            "A\tB",
            "A\u{0}",
            "A\u{7f}",
            "A\u{85}",
            "A\u{2028}B",
            "A\u{2029}B",
            "\u{202a}A",
            "\u{202b}A",
            "\u{202c}A",
            "\u{202d}A",
            "\u{202e}A",
            "\u{2066}A",
            "\u{2067}A",
            "\u{2068}A",
            "\u{2069}A",
            "A\u{200e}",
            "A\u{200f}",
            "A\u{61c}",
            "A\u{200b}",
            "A\u{ad}",
            "\u{feff}A",
            "e\u{301}",
            "\u{212b}",
            "\u{1100}\u{1161}",
            "\u{f900}",
            "\u{e000}",
        ],
    ),
];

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
