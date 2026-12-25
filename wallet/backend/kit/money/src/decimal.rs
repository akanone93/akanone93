// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one accepted form of a decimal number as text: an optional `-`, digits without a leading
//! zero, and after a point at least one decimal. Signs like `+`, spaces, separators of thousands,
//! exponents, digits of other scripts and `-0` are refused, so that one number has one meaning.

use crate::MoneyError;

/// Reads a decimal number and gives it multiplied by ten to the power of `decimals`.
pub(crate) fn parse(text: &str, decimals: u8) -> Result<i128, MoneyError> {
    let (is_negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((_, "")) => return Err(MoneyError::MalformedText),
        Some(parts) => parts,
        None => (unsigned, ""),
    };
    if whole.is_empty() || (whole.len() > 1 && whole.starts_with('0')) {
        return Err(MoneyError::MalformedText);
    }
    let digits = append(append(0, whole)?, fraction)?;
    let missing = usize::from(decimals)
        .checked_sub(fraction.len())
        .ok_or(MoneyError::TooManyDecimals)?;
    let magnitude = (0..missing).try_fold(digits, |number, _| push(number, 0))?;
    match (is_negative, magnitude) {
        (true, 0) => Err(MoneyError::MalformedText),
        (true, _) => magnitude.checked_neg().ok_or(MoneyError::OutOfRange),
        (false, _) => Ok(magnitude),
    }
}

/// Writes a number of smallest units with exactly `decimals` decimals.
pub(crate) fn write(units: i128, decimals: u8) -> String {
    let decimals = usize::from(decimals);
    let width = decimals.saturating_add(1);
    let digits = format!("{:0>width$}", units.unsigned_abs());
    let point = digits.len().saturating_sub(decimals);
    let mut text = String::with_capacity(digits.len().saturating_add(2));
    if units < 0 {
        text.push('-');
    }
    for (place, digit) in digits.chars().enumerate() {
        if place == point {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

fn append(number: i128, digits: &str) -> Result<i128, MoneyError> {
    digits.chars().try_fold(number, |number, character| {
        let digit = character.to_digit(10).ok_or(MoneyError::MalformedText)?;
        push(number, digit)
    })
}

fn push(number: i128, digit: u32) -> Result<i128, MoneyError> {
    number
        .checked_mul(10)
        .and_then(|shifted| shifted.checked_add(i128::from(digit)))
        .ok_or(MoneyError::OutOfRange)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use crate::{Currency, Money, MoneyError};

    fn read(code: &str, text: &str) -> Result<i64, MoneyError> {
        Money::from_decimal_text(Currency::parse(code)?, text).map(Money::minor_units)
    }

    // Verifies: ARC-052.
    // Example: ARC-052/a.
    #[test]
    fn a_text_with_too_many_decimals_is_refused() {
        let refusal = read("ETB", "12.505").unwrap_err();
        assert_eq!(refusal, MoneyError::TooManyDecimals);
        assert_eq!(refusal.code(), "WLT-0002");
        for (code, text) in [("ETB", "12.500"), ("RWF", "1.0"), ("KWD", "0.0000")] {
            assert_eq!(read(code, text), Err(MoneyError::TooManyDecimals));
        }
    }

    // Verifies: ARC-052.
    #[test]
    fn a_text_gives_exactly_its_amount() {
        let amounts = [
            ("ETB", "0", 0),
            ("ETB", "12.5", 1_250),
            ("ETB", "-0.01", -1),
            ("RWF", "12", 12),
            ("KWD", "1.005", 1_005),
            ("CLF", "1.0001", 10_001),
        ];
        for (code, text, units) in amounts {
            assert_eq!(read(code, text), Ok(units));
        }
    }

    // Verifies: ARC-052.
    #[test]
    fn an_amount_is_written_with_all_its_decimals() {
        let texts = [
            ("ETB", 0, "0.00"),
            ("ETB", 5, "0.05"),
            ("ETB", -5, "-0.05"),
            ("RWF", 0, "0"),
            ("RWF", -7, "-7"),
            ("KWD", 1_005, "1.005"),
            ("ETB", i64::MAX, "92233720368547758.07"),
            ("ETB", i64::MIN, "-92233720368547758.08"),
            ("RWF", i64::MIN, "-9223372036854775808"),
            ("KWD", i64::MAX, "9223372036854775.807"),
        ];
        for (code, units, text) in texts {
            let amount = Money::new(Currency::parse(code).unwrap(), units);
            assert_eq!(amount.to_decimal_text(), text);
            assert_eq!(read(code, text), Ok(units));
        }
    }

    // Verifies: ARC-052.
    #[test]
    fn a_text_in_another_form_is_refused() {
        let texts = [
            "",
            "-",
            ".",
            "-.",
            ".5",
            "5.",
            "-.5",
            "+5",
            "--5",
            "5-",
            "05",
            "00",
            "-0",
            "-0.00",
            "1,000",
            "1 000",
            " 1",
            "1 ",
            "1\n",
            "1.2.3",
            "1e3",
            "0x1",
            "NaN",
            "inf",
            "1.-5",
            "1.+5",
            "\u{0661}",
            "\u{ff11}",
            "1\u{0}",
            "\u{2212}5",
        ];
        for text in texts {
            assert_eq!(
                read("CLF", text),
                Err(MoneyError::MalformedText),
                "{text:?}"
            );
        }
    }

    // Verifies: ARC-052.
    #[test]
    fn a_number_that_does_not_fit_is_refused() {
        let long = "9".repeat(10_000);
        let texts = [
            "92233720368547758.08",
            "-92233720368547758.09",
            long.as_str(),
        ];
        for text in texts {
            assert_eq!(read("ETB", text), Err(MoneyError::OutOfRange));
        }
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(2),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: ARC-052.
        #[test]
        fn writing_and_reading_gives_the_same_amount(
            code in prop::sample::select(vec!["RWF", "ETB", "KWD", "CLF"]),
            units in any::<i64>(),
        ) {
            let currency = Currency::parse(code).unwrap();
            let amount = Money::new(currency, units);
            let again = Money::from_decimal_text(currency, &amount.to_decimal_text());
            prop_assert_eq!(again, Ok(amount));
        }

        // Verifies: ARC-052.
        #[test]
        fn an_accepted_text_is_written_back_with_its_value(
            code in prop::sample::select(vec!["RWF", "ETB", "KWD", "CLF"]),
            text in "-?[0-9]{1,20}(\\.[0-9]{1,5})?",
        ) {
            let currency = Currency::parse(code).unwrap();
            if let Ok(amount) = Money::from_decimal_text(currency, &text) {
                let written = amount.to_decimal_text();
                let added = written.strip_prefix(text.as_str()).unwrap();
                prop_assert!(added.chars().all(|character| matches!(character, '0' | '.')));
            }
        }

        // Verifies: ARC-052.
        #[test]
        fn no_text_makes_the_reader_panic(text in any::<String>()) {
            for code in ["RWF", "ETB", "KWD", "CLF"] {
                let _ = read(code, &text);
            }
        }
    }
}
