// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64url without padding, in its one form.

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Exactly `N` bytes, or nothing: for another length, another letter, or unused bits.
pub(crate) fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0_u8; N];
    let mut places = out.iter_mut();
    let (mut held, mut bits) = (0_u32, 0_u32);
    for letter in text.bytes() {
        let value = LETTERS.iter().position(|known| *known == letter)?;
        held = (held << 6 | u32::try_from(value).ok()?) & 0x3fff;
        bits = bits.checked_add(6)?;
        if let Some(rest) = bits.checked_sub(8) {
            bits = rest;
            *places.next()? = u8::try_from(held.checked_shr(bits)? & 0xff).ok()?;
        }
    }
    let unused = held & !u32::MAX.checked_shl(bits)?;
    (places.next().is_none() && bits < 6 && unused == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: SCR-050.
    #[test]
    fn only_the_one_form_is_read() {
        assert_eq!(decode::<2>("AQI"), Some([1, 2]));
        for wrong in ["AQ", "AQID", "AQJ", "AQI=", "AQ+", ""] {
            assert_eq!(decode::<2>(wrong), None, "{wrong}");
        }
    }
}
