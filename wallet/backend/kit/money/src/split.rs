// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Splitting a whole into parts without losing a unit.

use crate::MoneyError;
use crate::rounding::divide_half_even;

/// Splits `units` in proportion to the weights. The sum of the parts is always `units`.
pub(crate) fn by_weights(units: i64, weights: &[u64]) -> Result<Vec<i128>, MoneyError> {
    let total = sum(weights.iter().map(|weight| i128::from(*weight)))?;
    if total == 0 {
        return Err(MoneyError::NoReceivers);
    }
    // The split works on the size of the amount; the direction is put back at the end.
    let size = i128::from(units.unsigned_abs());
    let mut parts = weights
        .iter()
        .map(|weight| divide_half_even(size.checked_mul(i128::from(*weight))?, total))
        .collect::<Option<Vec<i128>>>()
        .ok_or(MoneyError::Overflow)?;
    let given = sum(parts.iter().copied())?;
    let mut difference = size.checked_sub(given).ok_or(MoneyError::Overflow)?;
    for (part, _) in parts
        .iter_mut()
        .zip(weights)
        .filter(|(_, weight)| **weight > 0)
    {
        let corrected = part.checked_add(difference).ok_or(MoneyError::Overflow)?;
        *part = corrected.max(0);
        difference = corrected.min(0);
        if difference == 0 {
            break;
        }
    }
    if units < 0 {
        parts
            .iter_mut()
            .try_for_each(|part| {
                *part = part.checked_neg()?;
                Some(())
            })
            .ok_or(MoneyError::Overflow)?;
    }
    Ok(parts)
}

fn sum(mut numbers: impl Iterator<Item = i128>) -> Result<i128, MoneyError> {
    numbers
        .try_fold(0_i128, i128::checked_add)
        .ok_or(MoneyError::Overflow)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use std::num::NonZeroU16;

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use crate::{Currency, Money, MoneyError, Ppm};

    fn amount(units: i64) -> Money {
        Money::new(Currency::parse("ETB").unwrap(), units)
    }

    fn units(parts: Result<Vec<Money>, MoneyError>) -> Vec<i64> {
        parts.unwrap().into_iter().map(Money::minor_units).collect()
    }

    fn equally(whole: i64, receivers: u16) -> Vec<i64> {
        units(amount(whole).split_equally(NonZeroU16::new(receivers).unwrap()))
    }

    fn sum(parts: &[i64]) -> i128 {
        parts.iter().map(|part| i128::from(*part)).sum()
    }

    // Verifies: ARC-051.
    // Example: ARC-051/a.
    #[test]
    fn the_first_receiver_takes_the_difference() {
        assert_eq!(equally(100, 3), [34, 33, 33]);
        assert_eq!(equally(-100, 3), [-34, -33, -33]);
        assert_eq!(equally(101, 3), [33, 34, 34]);
    }

    // Verifies: ARC-051.
    #[test]
    fn no_part_turns_against_the_amount() {
        assert_eq!(equally(3, 5), [0, 0, 1, 1, 1]);
        assert_eq!(equally(-3, 5), [0, 0, -1, -1, -1]);
        assert_eq!(equally(2, 5), [2, 0, 0, 0, 0]);
        assert_eq!(equally(0, 3), [0, 0, 0]);
    }

    // Verifies: ARC-051.
    #[test]
    fn limits_are_split_without_loss() {
        for whole in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX] {
            for receivers in [1, 2, 3, 7, u16::MAX] {
                let parts = equally(whole, receivers);
                assert_eq!(parts.len(), usize::from(receivers));
                assert_eq!(sum(&parts), i128::from(whole));
            }
            let parts = units(amount(whole).split_by_weights(&[u64::MAX, u64::MAX, 1]));
            assert_eq!(sum(&parts), i128::from(whole));
        }
    }

    // Verifies: ARC-051.
    #[test]
    fn a_receiver_without_a_weight_gets_nothing() {
        assert_eq!(
            units(amount(100).split_by_weights(&[0, 1, 1, 1])),
            [0, 34, 33, 33]
        );
    }

    // Verifies: ARC-051.
    #[test]
    fn a_split_without_receivers_is_refused() {
        for weights in [&[][..], &[0], &[0, 0]] {
            assert_eq!(
                amount(100).split_by_weights(weights),
                Err(MoneyError::NoReceivers)
            );
        }
    }

    // Verifies: ARC-051.
    #[test]
    fn shares_have_to_be_the_whole() {
        let shares = |parts: &[i32]| -> Vec<Ppm> {
            parts.iter().map(|part| Ppm::new(*part).unwrap()).collect()
        };
        let accepted = amount(1_001).split_by_shares(&shares(&[700_000, 300_000]));
        assert_eq!(units(accepted), [701, 300]);
        for refused in [&[][..], &[999_999], &[1_000_000, 1], &[i32::MAX, i32::MAX]] {
            let answer = amount(1_001).split_by_shares(&shares(refused));
            assert_eq!(answer, Err(MoneyError::SharesNotWhole));
        }
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(4),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: ARC-051.
        #[test]
        fn equal_parts_add_up_to_the_amount(
            code in prop::sample::select(vec!["RWF", "ETB", "KWD", "CLF"]),
            whole in prop_oneof![any::<i64>(), -2_000..2_000_i64],
            receivers in 1..=2_000_u16,
        ) {
            let currency = Currency::parse(code).unwrap();
            let receivers = NonZeroU16::new(receivers).unwrap();
            let parts = Money::new(currency, whole).split_equally(receivers).unwrap();
            prop_assert_eq!(parts.len(), usize::from(receivers.get()));
            prop_assert!(parts.iter().all(|part| part.currency() == currency));
            prop_assert_eq!(sum(&units(Ok(parts))), i128::from(whole));
        }

        // Verifies: ARC-051.
        #[test]
        fn weighted_parts_add_up_and_stay_near_their_share(
            whole in prop_oneof![any::<i64>(), -200..200_i64],
            weights in prop::collection::vec(prop_oneof![any::<u64>(), 0..5_u64], 1..40),
        ) {
            prop_assume!(weights.iter().any(|weight| *weight > 0));
            let parts = units(amount(whole).split_by_weights(&weights));
            prop_assert_eq!(sum(&parts), i128::from(whole));
            prop_assert!(parts.iter().all(|part| *part == 0 || (*part < 0) == (whole < 0)));

            let first = weights.iter().position(|weight| *weight > 0).unwrap();
            let total: i128 = weights.iter().map(|weight| i128::from(*weight)).sum();
            let only_the_first_differs = parts.get(first) != Some(&0);
            for (place, (part, weight)) in parts.iter().zip(&weights).enumerate() {
                prop_assert!(*weight > 0 || *part == 0);
                if place != first && only_the_first_differs {
                    // Both products can be near the largest number, so they are not doubled.
                    let share = i128::from(whole) * i128::from(*weight);
                    let distance = (share - i128::from(*part) * total).abs();
                    prop_assert!(distance <= total - distance);
                }
            }
        }
    }
}
