// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fixed point with 18 places for the second calculations: no floating point beside money.

#![allow(clippy::arithmetic_side_effects, unreachable_pub)]

/// The number one.
pub const ONE: i128 = 1_000_000_000_000_000_000;

/// The product of two numbers, cut after the last place.
pub fn times(a: i128, b: i128) -> i128 {
    a * b / ONE
}

/// A whole power.
pub fn power(base: i128, exponent: u32) -> i128 {
    (0..exponent).fold(ONE, |all, _| times(all, base))
}

/// The largest number whose power of this degree does not pass `of`, which is above zero.
pub fn root(of: i128, degree: u32) -> i128 {
    let within = |guess: i128| {
        (0..degree)
            .try_fold(ONE, |all, _| Some(all.checked_mul(guess)? / ONE))
            .is_some_and(|all| all <= of)
    };
    let (mut low, mut high) = (0, of.max(ONE) + 1);
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if within(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}
