// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Crockford Base32: the alphabet and the text of 128-bit values.

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Number of characters of a 128-bit value.
pub(crate) const LEN_128: usize = 26;

/// The capital character of the five lowest bits of `value`.
pub(crate) fn symbol(value: u8) -> char {
    ALPHABET
        .get(usize::from(value & 31))
        .map_or('0', |byte| char::from(*byte))
}

/// The value of a capital character of the alphabet; no aliases are accepted.
pub(crate) fn value(symbol: u8) -> Option<u8> {
    let found = ALPHABET.iter().position(|known| *known == symbol)?;
    u8::try_from(found).ok()
}

/// Writes 128 bits as 26 capital characters.
pub(crate) fn encode(bits: u128) -> String {
    (0..LEN_128)
        .rev()
        .map(|place| {
            let shift = u32::try_from(place).unwrap_or(0).saturating_mul(5);
            let five = bits.checked_shr(shift).unwrap_or(0) & 31;
            symbol(u8::try_from(five).unwrap_or(0))
        })
        .collect()
}

/// Reads exactly 26 capital characters that stand for at most 128 bits.
pub(crate) fn decode(text: &[u8]) -> Option<u128> {
    if text.len() != LEN_128 || text.first().is_none_or(|first| *first > b'7') {
        return None;
    }
    text.iter().try_fold(0_u128, |bits, byte| {
        Some(bits.checked_mul(32)? | u128::from(value(*byte)?))
    })
}
