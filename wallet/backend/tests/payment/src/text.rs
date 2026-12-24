// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64 with padding, as the contracts carry bytes.

const SIGNS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The bytes as Base64.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let word = u32::from_be_bytes(word);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let six = usize::try_from(word.wrapping_shr(shift) & 63).unwrap_or(0);
            let sign = SIGNS.chars().nth(six).filter(|_| place <= chunk.len());
            out.push(sign.unwrap_or('='));
        }
    }
    out
}

/// The bytes of a Base64 text; nothing for a sign that does not belong to it.
#[must_use]
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut pool, mut bits) = (Vec::new(), 0_u32, 0_u32);
    for sign in text.chars().take_while(|sign| *sign != '=') {
        let value = SIGNS.chars().position(|known| known == sign)?;
        let value = u32::try_from(value).ok()?;
        pool = (pool.wrapping_shl(6) | value) & 0xffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from(pool.wrapping_shr(bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// The bytes as lower-case hexadecimal digits.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let digit = |value: u8| char::from_digit(u32::from(value), 16).unwrap_or('0');
    bytes
        .iter()
        .flat_map(|byte| [digit(byte >> 4), digit(byte & 0xf)])
        .collect()
}
