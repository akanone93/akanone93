// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exact division of products that do not fit 128 bits, and rounding half to even.

/// `a × b` as the high and the low half.
fn product(a: u128, b: u128) -> (u128, u128) {
    let mask = u128::from(u64::MAX);
    let (a_high, a_low) = (a >> 64, a & mask);
    let (b_high, b_low) = (b >> 64, b & mask);
    let low = a_low.wrapping_mul(b_low);
    let left = a_low.wrapping_mul(b_high);
    let right = a_high.wrapping_mul(b_low);
    let middle = (low >> 64)
        .wrapping_add(left & mask)
        .wrapping_add(right & mask);
    let high = a_high
        .wrapping_mul(b_high)
        .wrapping_add(left >> 64)
        .wrapping_add(right >> 64)
        .wrapping_add(middle >> 64);
    (high, (low & mask) | (middle << 64))
}

/// Quotient and remainder of `a × b / c`; nothing if `c` is zero or above 2^127, or if the
/// quotient does not fit.
pub(crate) fn mul_div(a: u128, b: u128, c: u128) -> Option<(u128, u128)> {
    let (high, low) = product(a, b);
    if c == 0 || c > (1_u128 << 127) || high >= c {
        return None;
    }
    let mut rest = high;
    let mut quotient = 0_u128;
    for bit in (0..128_u32).rev() {
        rest = (rest << 1) | ((low >> bit) & 1);
        quotient <<= 1;
        if rest >= c {
            rest = rest.wrapping_sub(c);
            quotient |= 1;
        }
    }
    Some((quotient, rest))
}

/// `dividend / divisor`, rounded half to even; nothing for a divisor of zero.
pub(crate) fn half_even(dividend: u128, divisor: u128) -> Option<u128> {
    let quotient = dividend.checked_div(divisor)?;
    let rest = dividend.checked_rem(divisor)?;
    let other = divisor.checked_sub(rest)?;
    let up = rest > other || (rest == other && quotient & 1 == 1);
    quotient.checked_add(u128::from(up))
}
