// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a public key and a signature must be beyond their length.
//!
//! The library that checks the signatures asks only for the length of an Ed25519 key, so the
//! question whether it is a genuine point is answered here. Everything in this file is public, so
//! nothing here has to take the same time for every input.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, ParsedPublicKey};

/// Whether these are the 65 bytes of an uncompressed point of P-256.
pub(crate) fn is_p256_point(public: &[u8]) -> bool {
    public.len() == 65
        && public.first() == Some(&4)
        && ParsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public).is_ok()
}

/// The order of P-256.
const ORDER: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xbc, 0xe6,
    0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51,
];

/// Half of the order of P-256, rounded down: the largest `s` of a low signature.
const HALF: [u8; 32] = [
    0x7f, 0xff, 0xff, 0xff, 0x80, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xde,
    0x73, 0x7d, 0x56, 0xd3, 0x8b, 0xcf, 0x42, 0x79, 0xdc, 0xe5, 0x61, 0x7e, 0x31, 0x92, 0xa8,
];

/// Whether `s`, the second half of an ES256 signature, is at most half of the order. With `s` also
/// the order minus `s` fits, so only one of the two may count.
pub(crate) fn has_low_s(signature: &[u8]) -> bool {
    signature
        .split_at_checked(32)
        .is_some_and(|(_, s)| s.len() == 32 && s <= HALF.as_slice())
}

/// Turns a high `s` into the order minus `s`, which fits the same key and bytes. A value above the
/// order stays wrong.
pub(crate) fn lower_s(signature: &mut [u8]) {
    if has_low_s(signature) {
        return;
    }
    let mut borrow = false;
    let digits = signature.iter_mut().skip(32).rev();
    for (digit, order) in digits.zip(ORDER.iter().rev()) {
        (*digit, borrow) = order.borrowing_sub(*digit, borrow);
    }
}

/// Whether these are the 32 bytes of an Ed25519 key: the one text (RFC 8032 §5.1.3) of a genuine
/// point that is not of small order. For a key of small order one signature fits every content.
pub(crate) fn is_ed25519_key(public: &[u8]) -> bool {
    let Some(y) = public.try_into().ok().and_then(Field::y_of) else {
        return false;
    };
    let square = y.times(y);
    let shifted = D.times(square);
    // The curve is x^2 = above / below, and `below` is never zero.
    let above = square.plus(MINUS_ONE);
    let below = shifted.plus(ONE);
    // Zero for the points of order 1 and 2, of order 4, and of order 8, in this turn.
    let eight = shifted
        .times(square)
        .plus(square)
        .plus(square)
        .plus(MINUS_ONE);
    let small = above.times(y).times(eight).reduced() == ZERO;
    !small && above.times(below).is_square()
}

/// A number modulo 2^255 - 19, the field of Ed25519, as four digits of 64 bits, the lowest first.
/// It lies below 2^256, so a number can have three forms until [`Field::reduced`].
#[derive(Clone, Copy, PartialEq, Eq)]
struct Field([u64; 4]);

/// 2^256 is 38 more than twice the modulus.
const FOLD: u64 = 38;
const ZERO: Field = Field([0; 4]);
const ONE: Field = Field([1, 0, 0, 0]);
const MODULUS: [u64; 4] = [0xffff_ffff_ffff_ffed, u64::MAX, u64::MAX, u64::MAX >> 1];
const MINUS_ONE: Field = Field([0xffff_ffff_ffff_ffec, u64::MAX, u64::MAX, u64::MAX >> 1]);
/// The constant `d` of the curve, -121665/121666 (RFC 8032 §5.1).
const D: Field = Field([
    0x75eb_4dca_1359_78a3,
    0x0070_0a4d_4141_d8ab,
    0x8cc7_4079_7779_e898,
    0x5203_6cee_2b6f_fe73,
]);

impl Field {
    /// The coordinate `y` of an encoded point, without the sign of `x`. A `y` that is not below
    /// the modulus would be a second text of the same key.
    fn y_of(public: &[u8; 32]) -> Option<Self> {
        let mut digits = [0; 4];
        for (digit, bytes) in digits.iter_mut().zip(public.as_chunks().0) {
            *digit = u64::from_le_bytes(*bytes);
        }
        let [.., last] = &mut digits;
        *last &= u64::MAX >> 1;
        let y = Self(digits);
        (y.reduced() == y).then_some(y)
    }

    /// The number `digits` plus `carry` times 2^256.
    fn fold(mut digits: [u64; 4], mut carry: u64) -> Self {
        while carry != 0 {
            carry = carry.wrapping_mul(FOLD);
            for digit in &mut digits {
                let over;
                (*digit, over) = digit.overflowing_add(carry);
                carry = u64::from(over);
            }
        }
        Self(digits)
    }

    fn plus(self, other: Self) -> Self {
        let (mut digits, mut carry) = (self.0, false);
        for (digit, more) in digits.iter_mut().zip(other.0) {
            (*digit, carry) = digit.carrying_add(more, carry);
        }
        Self::fold(digits, u64::from(carry))
    }

    fn times(self, other: Self) -> Self {
        let mut wide = [0_u64; 8];
        for (place, one) in self.0.into_iter().enumerate() {
            let (mut carry, mut slots) = (0, wide.iter_mut().skip(place));
            for (two, slot) in other.0.into_iter().zip(slots.by_ref()) {
                (*slot, carry) = one.carrying_mul_add(two, *slot, carry);
            }
            if let Some(slot) = slots.next() {
                *slot = carry;
            }
        }
        let (mut digits, mut carry) = ([0; 4], 0);
        let halves = wide.iter().zip(wide.iter().skip(4));
        for (digit, (low, high)) in digits.iter_mut().zip(halves) {
            (*digit, carry) = high.carrying_mul_add(FOLD, *low, carry);
        }
        Self::fold(digits, carry)
    }

    /// The one form below the modulus.
    fn reduced(self) -> Self {
        let mut number = self;
        loop {
            let (mut less, mut borrow) = (number.0, false);
            for (digit, modulus) in less.iter_mut().zip(MODULUS) {
                (*digit, borrow) = digit.borrowing_sub(modulus, borrow);
            }
            if borrow {
                return number;
            }
            number = Self(less);
        }
    }

    /// Whether a number other than zero has a square root: its power with half of the modulus
    /// less one is then 1. This exponent, 2^254 - 10, has a one at each of its 254 places except
    /// the first and the fourth from the end.
    fn is_square(self) -> bool {
        let power = (0..254).rev().fold(ONE, |power, place| {
            let square = power.times(power);
            if place == 0 || place == 3 {
                square
            } else {
                square.times(self)
            }
        });
        power.reduced() == ONE
    }
}
