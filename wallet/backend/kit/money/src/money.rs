// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts of one currency.

use std::cmp::Ordering;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU128};

use crate::rounding::divide_half_even;
use crate::{Currency, MoneyError, PositiveMoney, Ppm, decimal, split};

/// An amount: a whole number of the smallest unit of one currency. Calculations refuse to overflow
/// and to mix currencies. `Debug` shows the currency only, because amounts do not belong in logs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Money {
    currency: Currency,
    minor_units: i64,
}

impl Money {
    /// An amount of `minor_units` of the smallest unit of the currency. Every number is accepted;
    /// see [`Self::require_positive`] for amounts of a request.
    #[must_use]
    pub const fn new(currency: Currency, minor_units: i64) -> Self {
        Self {
            currency,
            minor_units,
        }
    }

    /// Divides once at the end of a calculation and rounds half to even to the smallest unit.
    /// `dividend` and `divisor` carry the whole calculation, so that nothing is rounded before.
    ///
    /// # Errors
    ///
    /// [`MoneyError::Overflow`] if the divisor or the result is too large.
    pub fn from_fraction(
        currency: Currency,
        dividend: i128,
        divisor: NonZeroU128,
    ) -> Result<Self, MoneyError> {
        let divisor = i128::try_from(divisor.get()).map_err(|_| MoneyError::Overflow)?;
        let units = divide_half_even(dividend, divisor).ok_or(MoneyError::Overflow)?;
        Self::from_units(currency, units)
    }

    /// Reads the decimal text of confirmations and files, for example `12.50`. Refuses more
    /// decimals than the currency has and every form other than an optional `-`, digits without a
    /// leading zero, a point and decimals.
    ///
    /// # Errors
    ///
    /// [`MoneyError::TooManyDecimals`], [`MoneyError::MalformedText`] or
    /// [`MoneyError::OutOfRange`].
    pub fn from_decimal_text(currency: Currency, text: &str) -> Result<Self, MoneyError> {
        let units = decimal::parse(text, currency.decimals())?;
        let minor_units = i64::try_from(units).map_err(|_| MoneyError::OutOfRange)?;
        Ok(Self::new(currency, minor_units))
    }

    /// Writes the amount without the currency, always with all decimals of the currency. Reading
    /// the text again gives the same amount.
    #[must_use]
    pub fn to_decimal_text(self) -> String {
        decimal::write(i128::from(self.minor_units), self.currency.decimals())
    }

    /// The currency of the amount.
    #[must_use]
    pub const fn currency(self) -> Currency {
        self.currency
    }

    /// The amount as a number of smallest units.
    #[must_use]
    pub const fn minor_units(self) -> i64 {
        self.minor_units
    }

    /// Gives the amount in the type that functions which move money ask for, if it is above zero, as
    /// every amount in a request has to be.
    ///
    /// # Errors
    ///
    /// [`MoneyError::NotPositive`] for zero and below.
    pub const fn require_positive(self) -> Result<PositiveMoney, MoneyError> {
        if self.minor_units > 0 {
            Ok(PositiveMoney::checked(self))
        } else {
            Err(MoneyError::NotPositive)
        }
    }

    /// Adds two amounts of one currency.
    ///
    /// # Errors
    ///
    /// [`MoneyError::CurrencyMismatch`] or [`MoneyError::Overflow`].
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyError> {
        self.require_same_currency(other)?;
        let sum = self.minor_units.checked_add(other.minor_units);
        sum.map(|units| Self::new(self.currency, units))
            .ok_or(MoneyError::Overflow)
    }

    /// Takes `other` away from this amount. The result can be below zero.
    ///
    /// # Errors
    ///
    /// [`MoneyError::CurrencyMismatch`] or [`MoneyError::Overflow`].
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyError> {
        self.require_same_currency(other)?;
        let rest = self.minor_units.checked_sub(other.minor_units);
        rest.map(|units| Self::new(self.currency, units))
            .ok_or(MoneyError::Overflow)
    }

    /// Turns the direction of the amount round.
    ///
    /// # Errors
    ///
    /// [`MoneyError::Overflow`] for the lowest number, which has no counterpart.
    pub fn checked_neg(self) -> Result<Self, MoneyError> {
        let turned = self.minor_units.checked_neg();
        turned
            .map(|units| Self::new(self.currency, units))
            .ok_or(MoneyError::Overflow)
    }

    /// Takes the amount `count` times.
    ///
    /// # Errors
    ///
    /// [`MoneyError::Overflow`] if the result is too large.
    pub fn checked_mul(self, count: i64) -> Result<Self, MoneyError> {
        let product = self.minor_units.checked_mul(count);
        product
            .map(|units| Self::new(self.currency, units))
            .ok_or(MoneyError::Overflow)
    }

    /// Compares two amounts of one currency.
    ///
    /// # Errors
    ///
    /// [`MoneyError::CurrencyMismatch`] if the currencies differ.
    pub fn checked_cmp(self, other: Self) -> Result<Ordering, MoneyError> {
        self.require_same_currency(other)?;
        Ok(self.minor_units.cmp(&other.minor_units))
    }

    /// The given percentage of the amount, rounded half to even once.
    ///
    /// # Errors
    ///
    /// [`MoneyError::Overflow`] if a percentage above 100% makes the result too large.
    pub fn percentage(self, percentage: Ppm) -> Result<Self, MoneyError> {
        let product = i128::from(self.minor_units).checked_mul(i128::from(percentage.parts()));
        let units = product
            .and_then(|product| divide_half_even(product, i128::from(Ppm::WHOLE.parts())))
            .ok_or(MoneyError::Overflow)?;
        Self::from_units(self.currency, units)
    }

    /// Splits the amount into equal parts whose sum is the amount. See [`Self::split_by_weights`]
    /// for the rounding.
    ///
    /// # Errors
    ///
    /// None is expected; an overflow would be refused with [`MoneyError::Overflow`].
    pub fn split_equally(self, parts: NonZeroU16) -> Result<Vec<Self>, MoneyError> {
        self.split_by_weights(&vec![1; usize::from(parts.get())])
    }

    /// Splits the amount by percentages that together are exactly 100%. See
    /// [`Self::split_by_weights`] for the rounding.
    ///
    /// # Errors
    ///
    /// [`MoneyError::SharesNotWhole`] if the percentages do not add up to 100%.
    pub fn split_by_shares(self, shares: &[Ppm]) -> Result<Vec<Self>, MoneyError> {
        let sum = shares.iter().try_fold(0_i64, |sum, share| {
            sum.checked_add(i64::from(share.parts()))
        });
        if sum != Some(i64::from(Ppm::WHOLE.parts())) {
            return Err(MoneyError::SharesNotWhole);
        }
        let weights: Vec<u64> = shares
            .iter()
            .map(|share| u64::from(share.parts().unsigned_abs()))
            .collect();
        self.split_by_weights(&weights)
    }

    /// Splits the amount in proportion to the weights into parts whose sum is the amount. Each part
    /// is rounded down, and the units that are left go one each to the receivers in the given
    /// order, beginning with the first. So no part is wrong by more than one unit. The parts of an
    /// amount below zero are those of its counterpart, turned round. A weight of zero gives a part
    /// of zero.
    ///
    /// # Errors
    ///
    /// [`MoneyError::NoReceivers`] if no weight is above zero.
    pub fn split_by_weights(self, weights: &[u64]) -> Result<Vec<Self>, MoneyError> {
        split::by_weights(self.minor_units, weights)?
            .into_iter()
            .map(|units| Self::from_units(self.currency, units))
            .collect()
    }

    pub(crate) fn from_units(currency: Currency, units: i128) -> Result<Self, MoneyError> {
        let minor_units = i64::try_from(units).map_err(|_| MoneyError::Overflow)?;
        Ok(Self::new(currency, minor_units))
    }

    fn require_same_currency(self, other: Self) -> Result<(), MoneyError> {
        if self.currency == other.currency {
            Ok(())
        } else {
            Err(MoneyError::CurrencyMismatch)
        }
    }
}

impl fmt::Debug for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Money({}, amount hidden)", self.currency.code())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use super::*;

    fn birr(units: i64) -> Money {
        Money::new(Currency::parse("ETB").unwrap(), units)
    }

    fn naira(units: i64) -> Money {
        Money::new(Currency::parse("NGN").unwrap(), units)
    }

    // Verifies: ARC-050.
    #[test]
    fn two_currencies_are_never_mixed() {
        let mismatch = Err(MoneyError::CurrencyMismatch);
        assert_eq!(birr(1).checked_add(naira(1)), mismatch);
        assert_eq!(birr(1).checked_sub(naira(1)), mismatch);
        assert_eq!(
            birr(1).checked_cmp(naira(1)),
            Err(MoneyError::CurrencyMismatch)
        );
        assert_ne!(birr(1), naira(1));
        assert_ne!(birr(0), naira(0));
    }

    // Verifies: ARC-050.
    #[test]
    fn a_result_that_does_not_fit_is_refused() {
        let overflow = Err(MoneyError::Overflow);
        assert_eq!(birr(i64::MAX).checked_add(birr(1)), overflow);
        assert_eq!(birr(i64::MIN).checked_add(birr(-1)), overflow);
        assert_eq!(birr(i64::MIN).checked_sub(birr(1)), overflow);
        assert_eq!(birr(0).checked_sub(birr(i64::MIN)), overflow);
        assert_eq!(birr(i64::MIN).checked_neg(), overflow);
        assert_eq!(birr(i64::MIN).checked_mul(-1), overflow);
        assert_eq!(birr(i64::MAX).checked_mul(2), overflow);
        assert_eq!(
            birr(i64::MAX).percentage(Ppm::new(1_000_001).unwrap()),
            overflow
        );
        assert_eq!(
            birr(i64::MIN).percentage(Ppm::new(i32::MAX).unwrap()),
            overflow
        );
    }

    // Verifies: ARC-050.
    #[test]
    fn results_at_the_limit_are_exact() {
        assert_eq!(birr(i64::MAX).checked_add(birr(i64::MIN)), Ok(birr(-1)));
        assert_eq!(birr(i64::MIN).checked_sub(birr(i64::MIN)), Ok(birr(0)));
        assert_eq!(birr(i64::MAX).checked_neg(), Ok(birr(-i64::MAX)));
        assert_eq!(birr(i64::MIN).checked_mul(1), Ok(birr(i64::MIN)));
        assert_eq!(birr(i64::MIN).percentage(Ppm::WHOLE), Ok(birr(i64::MIN)));
        assert_eq!(birr(i64::MAX).percentage(Ppm::ZERO), Ok(birr(0)));
        assert_eq!(
            birr(i64::MIN).checked_cmp(birr(i64::MAX)),
            Ok(Ordering::Less)
        );
    }

    // Verifies: ARC-050.
    #[test]
    fn a_request_needs_an_amount_above_zero() {
        for units in [1, i64::MAX] {
            let amount = birr(units).require_positive().unwrap();
            assert_eq!(amount.money(), birr(units));
            assert_eq!(Money::from(amount), birr(units));
            assert_eq!(amount.minor_units(), units);
            assert_eq!(amount.currency(), birr(units).currency());
            assert_eq!(format!("{amount:?}"), "PositiveMoney(ETB, amount hidden)");
        }
        for units in [0, -1, i64::MIN] {
            assert_eq!(birr(units).require_positive(), Err(MoneyError::NotPositive));
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn a_percentage_is_rounded_half_to_even() {
        let one_and_a_half = Ppm::new(15_000).unwrap();
        for (units, part) in [
            (100, 2),
            (300, 4),
            (-100, -2),
            (33, 0),
            (34, 1),
            (10_000, 150),
        ] {
            assert_eq!(birr(units).percentage(one_and_a_half), Ok(birr(part)));
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn a_fraction_is_rounded_once_or_refused() {
        let currency = birr(0).currency();
        let fraction = |dividend, divisor| {
            Money::from_fraction(currency, dividend, NonZeroU128::new(divisor).unwrap())
        };
        assert_eq!(fraction(249, 100), Ok(birr(2)));
        assert_eq!(fraction(250, 100), Ok(birr(2)));
        assert_eq!(fraction(350, 100), Ok(birr(4)));
        assert_eq!(fraction(i128::from(i64::MAX), 1), Ok(birr(i64::MAX)));
        assert_eq!(
            fraction(i128::from(i64::MAX) + 1, 1),
            Err(MoneyError::Overflow)
        );
        assert_eq!(fraction(i128::MIN, 1), Err(MoneyError::Overflow));
        assert_eq!(fraction(1, u128::MAX), Err(MoneyError::Overflow));
    }

    // Verifies: ARC-050.
    #[test]
    fn the_debug_text_hides_the_amount() {
        assert_eq!(format!("{:?}", birr(471_113)), "Money(ETB, amount hidden)");
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(3),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: ARC-050.
        #[test]
        fn calculations_are_exact_or_refused(left in any::<i64>(), right in any::<i64>()) {
            let exact = |units: i128| {
                i64::try_from(units).map(birr).map_err(|_| MoneyError::Overflow)
            };
            let (wide_left, wide_right) = (i128::from(left), i128::from(right));
            prop_assert_eq!(birr(left).checked_add(birr(right)), exact(wide_left + wide_right));
            prop_assert_eq!(birr(left).checked_sub(birr(right)), exact(wide_left - wide_right));
            prop_assert_eq!(birr(left).checked_mul(right), exact(wide_left * wide_right));
            prop_assert_eq!(birr(left).checked_neg(), exact(-wide_left));
            prop_assert_eq!(birr(left).checked_cmp(birr(right)), Ok(left.cmp(&right)));
        }

        // Verifies: ARC-050.
        #[test]
        fn a_percentage_is_at_most_half_a_unit_away(
            units in any::<i64>(),
            parts in 0..=1_000_000_i32,
        ) {
            let part = birr(units).percentage(Ppm::new(parts).unwrap()).unwrap();
            let exact = i128::from(units) * i128::from(parts);
            let distance = (exact - i128::from(part.minor_units()) * 1_000_000).abs();
            prop_assert!(distance <= 500_000);
        }
    }
}
