// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exchange rates.

use crate::rounding::divide_half_even;
use crate::{Currency, Money, MoneyError, decimal};

const DECIMALS: u8 = 12;

/// The price of one unit of `base` in units of `quote`, exact to 12 decimals, with the moment at
/// which it ends. It refuses to convert any other currency and to convert after its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    base: Currency,
    quote: Currency,
    // The value multiplied by ten to the power of `DECIMALS`; always above zero.
    scaled: i128,
    valid_until_unix_ms: i64,
}

impl Rate {
    /// Reads a rate from its decimal text, for example `57.125`. The end is given in milliseconds
    /// since 1970-01-01T00:00:00Z.
    ///
    /// # Errors
    ///
    /// [`MoneyError::CurrencyMismatch`] if both currencies are the same,
    /// [`MoneyError::NotPositive`] for zero and below, and the errors of the text:
    /// [`MoneyError::TooManyDecimals`], [`MoneyError::MalformedText`], [`MoneyError::OutOfRange`].
    pub fn parse(
        base: Currency,
        quote: Currency,
        value: &str,
        valid_until_unix_ms: i64,
    ) -> Result<Self, MoneyError> {
        if base == quote {
            return Err(MoneyError::CurrencyMismatch);
        }
        let scaled = decimal::parse(value, DECIMALS)?;
        if scaled <= 0 {
            return Err(MoneyError::NotPositive);
        }
        Ok(Self {
            base,
            quote,
            scaled,
            valid_until_unix_ms,
        })
    }

    /// The currency of which one unit is priced.
    #[must_use]
    pub const fn base(self) -> Currency {
        self.base
    }

    /// The currency of the price.
    #[must_use]
    pub const fn quote(self) -> Currency {
        self.quote
    }

    /// The end of the rate in milliseconds since 1970-01-01T00:00:00Z.
    #[must_use]
    pub const fn valid_until_unix_ms(self) -> i64 {
        self.valid_until_unix_ms
    }

    /// Writes the value as decimal text in its shortest form. Reading it again gives the same rate.
    #[must_use]
    pub fn value_text(self) -> String {
        let text = decimal::write(self.scaled, DECIMALS);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }

    /// Whether the rate counts at the given moment. At the moment of its end it no longer does.
    #[must_use]
    pub const fn is_valid_at(self, unix_ms: i64) -> bool {
        unix_ms < self.valid_until_unix_ms
    }

    /// Converts an amount of `base` into `quote`, rounded half to even once. `at_unix_ms` is the
    /// moment for which the rate has to count.
    ///
    /// # Errors
    ///
    /// [`MoneyError::CurrencyMismatch`] if the amount is not in `base`,
    /// [`MoneyError::RateExpired`] from the end of the rate on, and [`MoneyError::Overflow`] if the
    /// result is too large.
    pub fn convert(self, amount: Money, at_unix_ms: i64) -> Result<Money, MoneyError> {
        if amount.currency() != self.base {
            return Err(MoneyError::CurrencyMismatch);
        }
        if !self.is_valid_at(at_unix_ms) {
            return Err(MoneyError::RateExpired);
        }
        let units = self
            .quote_units(amount.minor_units())
            .ok_or(MoneyError::Overflow)?;
        Money::from_units(self.quote, units)
    }

    fn quote_units(self, base_units: i64) -> Option<i128> {
        // Only the difference of the decimals enters the calculation. An intermediate product that
        // does not fit then always belongs to a result that does not fit either.
        let more = self.quote.decimals().saturating_sub(self.base.decimals());
        let fewer = self.base.decimals().saturating_sub(self.quote.decimals());
        let dividend = i128::from(base_units)
            .checked_mul(self.scaled)?
            .checked_mul(10_i128.checked_pow(u32::from(more))?)?;
        let divisor = 10_i128.checked_pow(u32::from(DECIMALS.checked_add(fewer)?))?;
        divide_half_even(dividend, divisor)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use super::*;

    const END: i64 = 1_000;

    fn currency(code: &str) -> Currency {
        Currency::parse(code).unwrap()
    }

    fn rate(base: &str, quote: &str, value: &str) -> Result<Rate, MoneyError> {
        Rate::parse(currency(base), currency(quote), value, END)
    }

    fn convert(base: &str, quote: &str, value: &str, units: i64) -> Result<i64, MoneyError> {
        let amount = Money::new(currency(base), units);
        rate(base, quote, value)?
            .convert(amount, END - 1)
            .map(Money::minor_units)
    }

    // Verifies: ARC-050.
    #[test]
    fn a_rate_needs_a_value_above_zero_in_the_accepted_form() {
        let refusals = [
            ("0", MoneyError::NotPositive),
            ("0.000000000000", MoneyError::NotPositive),
            ("-1", MoneyError::NotPositive),
            ("1.0000000000001", MoneyError::TooManyDecimals),
            ("1e3", MoneyError::MalformedText),
            ("", MoneyError::MalformedText),
            (
                "999999999999999999999999999999999999999",
                MoneyError::OutOfRange,
            ),
        ];
        for (value, refusal) in refusals {
            assert_eq!(rate("USD", "ETB", value), Err(refusal));
        }
        assert_eq!(rate("ETB", "ETB", "1"), Err(MoneyError::CurrencyMismatch));
    }

    // Verifies: ARC-050.
    #[test]
    fn the_shortest_text_is_written() {
        let texts = [
            ("57.12500", "57.125"),
            ("100", "100"),
            ("0.000000000001", "0.000000000001"),
        ];
        for (value, shortest) in texts {
            assert_eq!(rate("USD", "ETB", value).unwrap().value_text(), shortest);
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn a_conversion_respects_the_decimals_of_both_currencies() {
        assert_eq!(convert("USD", "ETB", "57.125", 100), Ok(5_712));
        assert_eq!(convert("USD", "ETB", "57.135", 100), Ok(5_714));
        assert_eq!(convert("KWD", "RWF", "4700", 1_005), Ok(4_724));
        assert_eq!(convert("RWF", "KWD", "0.0002", 10_000), Ok(2_000));
        assert_eq!(convert("USD", "ETB", "57.125", -100), Ok(-5_712));
        assert_eq!(convert("USD", "ETB", "57.125", 0), Ok(0));
    }

    // Verifies: ARC-050.
    #[test]
    fn limits_are_converted_exactly_or_refused() {
        assert_eq!(convert("USD", "ETB", "1", i64::MIN), Ok(i64::MIN));
        assert_eq!(convert("RWF", "CLF", "0.0001", i64::MAX), Ok(i64::MAX));
        assert_eq!(convert("CLF", "RWF", "10000", i64::MAX), Ok(i64::MAX));
        assert_eq!(
            convert("USD", "ETB", "1.000000000001", i64::MAX),
            Err(MoneyError::Overflow)
        );
        let highest = "99999999999999999999999999";
        assert_eq!(
            convert("CLF", "RWF", highest, i64::MIN),
            Err(MoneyError::Overflow)
        );
        assert_eq!(convert("RWF", "CLF", highest, 1), Err(MoneyError::Overflow));
    }

    // Verifies: ARC-050.
    #[test]
    fn another_currency_and_an_ended_rate_are_refused() {
        let rate = rate("USD", "ETB", "57.125").unwrap();
        let birr = Money::new(currency("ETB"), 100);
        assert_eq!(rate.convert(birr, 0), Err(MoneyError::CurrencyMismatch));
        let dollars = Money::new(currency("USD"), 100);
        assert!(rate.convert(dollars, END - 1).is_ok());
        for moment in [END, END + 1, i64::MAX] {
            assert_eq!(rate.convert(dollars, moment), Err(MoneyError::RateExpired));
        }
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(5),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: ARC-050.
        #[test]
        fn writing_and_reading_gives_the_same_rate(value in "[1-9][0-9]{0,20}(\\.[0-9]{1,12})?") {
            let rate = rate("USD", "ETB", &value).unwrap();
            let again = Rate::parse(rate.base(), rate.quote(), &rate.value_text(), END);
            prop_assert_eq!(again, Ok(rate));
        }

        // Verifies: ARC-050.
        #[test]
        fn no_conversion_panics(
            base in prop::sample::select(vec!["RWF", "ETB", "KWD", "CLF"]),
            value in "[0-9]{1,26}(\\.[0-9]{1,12})?",
            units in any::<i64>(),
        ) {
            let _ = convert(base, "USD", &value, units);
        }
    }
}
