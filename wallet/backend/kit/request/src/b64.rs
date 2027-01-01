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

/// The bytes of a text of any length in the one form, or nothing.
pub(crate) fn decode_all(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    for letter in text.bytes() {
        let value = LETTERS.iter().position(|known| *known == letter)?;
        held = (held << 6 | u32::try_from(value).ok()?) & 0x3fff;
        bits = bits.checked_add(6)?;
        if let Some(rest) = bits.checked_sub(8) {
            bits = rest;
            out.push(u8::try_from(held.checked_shr(bits)? & 0xff).ok()?);
        }
    }
    let unused = held & !u32::MAX.checked_shl(bits)?;
    (bits < 6 && unused == 0).then_some(out)
}

/// The one form of these bytes.
pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    let letter = |held: u32| {
        let place = usize::try_from(held & 0x3f).unwrap_or(0);
        char::from(*LETTERS.get(place).unwrap_or(&b'A'))
    };
    for byte in bytes {
        held = (held << 8 | u32::from(*byte)) & 0x3fff;
        bits = bits.saturating_add(8);
        while let Some(rest) = bits.checked_sub(6) {
            bits = rest;
            out.push(letter(held.checked_shr(bits).unwrap_or(0)));
        }
    }
    if let Some(left) = 6_u32.checked_sub(bits).filter(|_| bits > 0) {
        out.push(letter(held.checked_shl(left).unwrap_or(0)));
    }
    out
}

/// The bytes of base64 as the JSON form of the interfaces carries it, padded or not; nothing for
/// any other text.
#[must_use]
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    if text.contains(['-', '_']) {
        return None;
    }
    decode_all(&text.replace('+', "-").replace('/', "_"))
}

/// Base64url without padding, as a browser writes a challenge.
#[must_use]
pub fn to_base64url(bytes: &[u8]) -> String {
    encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: SCR-050.
    #[test]
    fn base64_of_an_interface_is_read_padded_or_not() {
        for text in ["+/8=", "+/8"] {
            assert_eq!(from_base64(text), Some(vec![0xfb, 0xff]), "{text}");
        }
        for wrong in ["-_8=", "-_8", "+/9=", "+/8 "] {
            assert_eq!(from_base64(wrong), None, "{wrong}");
        }
        assert_eq!(to_base64url(&[0xfb, 0xff]), "-_8");
    }

    // Verifies: SCR-050.
    #[test]
    fn only_the_one_form_is_read() {
        assert_eq!(decode::<2>("AQI"), Some([1, 2]));
        for wrong in ["AQ", "AQID", "AQJ", "AQI=", "AQ+", ""] {
            assert_eq!(decode::<2>(wrong), None, "{wrong}");
        }
        // A letter too many carries no byte; its zero bits do not make it harmless.
        assert_eq!(decode::<3>("AQID"), Some([1, 2, 3]));
        assert_eq!(decode::<3>("AQIDA"), None);
        assert_eq!(decode_all("AQI"), Some(vec![1, 2]));
        for wrong in ["A", "AQIDA", "AQJ", "AQI=", "AQ+"] {
            assert_eq!(decode_all(wrong), None, "{wrong}");
        }
        assert_eq!(encode(&[1, 2]), "AQI");
        assert_eq!(encode(&[1, 2, 3]), "AQID");
        for bytes in [[0xff; 32], [0x5a; 32]] {
            assert_eq!(decode::<32>(&encode(&bytes)), Some(bytes));
        }
    }
}
