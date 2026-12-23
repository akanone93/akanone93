// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one place where a fraction becomes a whole number.

use std::cmp::Ordering;

/// Divides and rounds half to even. Gives nothing if the divisor is not above zero.
pub(crate) fn divide_half_even(dividend: i128, divisor: i128) -> Option<i128> {
    if divisor <= 0 {
        return None;
    }
    // The remainder is never below zero, so `lower` is the next whole number below the fraction.
    let lower = dividend.checked_div_euclid(divisor)?;
    let remainder = dividend.checked_rem_euclid(divisor)?;
    let missing = divisor.checked_sub(remainder)?;
    let is_even = lower.checked_rem_euclid(2)? == 0;
    match remainder.cmp(&missing) {
        Ordering::Less => Some(lower),
        Ordering::Equal if is_even => Some(lower),
        Ordering::Equal | Ordering::Greater => lower.checked_add(1),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use super::*;

    // Verifies: ARC-050.
    #[test]
    fn a_half_goes_to_the_even_neighbour() {
        let halves = [(-5, -2), (-3, -2), (-1, 0), (1, 0), (3, 2), (5, 2), (7, 4)];
        for (dividend, rounded) in halves {
            assert_eq!(divide_half_even(dividend, 2), Some(rounded));
        }
        assert_eq!(divide_half_even(249, 100), Some(2));
        assert_eq!(divide_half_even(251, 100), Some(3));
        assert_eq!(divide_half_even(-251, 100), Some(-3));
    }

    // Verifies: ARC-050.
    #[test]
    fn a_divisor_that_is_not_above_zero_is_refused() {
        for divisor in [0, -1, i128::MIN] {
            assert_eq!(divide_half_even(1, divisor), None);
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn the_largest_numbers_are_rounded() {
        assert_eq!(divide_half_even(i128::MAX, 1), Some(i128::MAX));
        assert_eq!(divide_half_even(i128::MIN, 1), Some(i128::MIN));
        assert_eq!(divide_half_even(i128::MAX, i128::MAX), Some(1));
        assert_eq!(divide_half_even(i128::MIN, i128::MAX), Some(-1));
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(1),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: ARC-050.
        #[test]
        fn the_result_is_at_most_half_a_unit_away(
            dividend in -(1_i128 << 120)..(1_i128 << 120),
            divisor in 1_i128..(1 << 100),
        ) {
            let rounded = divide_half_even(dividend, divisor).unwrap();
            let distance = (dividend - rounded * divisor).abs();
            prop_assert!(distance <= divisor - distance);
            prop_assert!(distance * 2 != divisor || rounded % 2 == 0);
            prop_assert_eq!(divide_half_even(-dividend, divisor), Some(-rounded));
        }
    }
}
