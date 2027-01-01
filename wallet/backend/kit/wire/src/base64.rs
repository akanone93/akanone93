// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64 of the standard alphabet, as the interfaces carry bytes.

/// The text of these bytes.
#[must_use]
pub fn write(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sign = |bits: u32| {
        let at = usize::try_from(bits & 63).unwrap_or(0);
        char::from(SIGNS.get(at).copied().unwrap_or(b'A'))
    };
    let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    for group in bytes.chunks(3) {
        let at = |n: usize| u32::from(group.get(n).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        out.push(sign(bits >> 18));
        out.push(sign(bits >> 12));
        out.push(if group.len() > 1 {
            sign(bits >> 6)
        } else {
            '='
        });
        out.push(if group.len() > 2 { sign(bits) } else { '=' });
    }
    out
}

/// The bytes of a text in base64; nothing for a sign outside the alphabet or bits left over.
#[must_use]
pub fn read(text: &str) -> Option<Vec<u8>> {
    let plain = text.trim_end_matches('=');
    let sound = text.len().is_multiple_of(4) && text.len().checked_sub(plain.len())? <= 2;
    sound.then_some(())?;
    let (mut out, mut bits, mut held) = (Vec::new(), 0_u32, 0_u32);
    for sign in plain.bytes() {
        let value = match sign {
            b'A'..=b'Z' => sign.checked_sub(b'A')?,
            b'a'..=b'z' => sign.checked_sub(b'a')?.checked_add(26)?,
            b'0'..=b'9' => sign.checked_sub(b'0')?.checked_add(52)?,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        held = held.checked_add(6)?;
        if let Some(rest) = held.checked_sub(8) {
            held = rest;
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
            bits &= (1_u32 << held).wrapping_sub(1);
        }
    }
    (bits == 0 && held < 6).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_one_form() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (&[0xfb, 0xff, 0xbf], "+/+/"),
        ] {
            assert_eq!(write(bytes), text);
            assert_eq!(read(text).as_deref(), Some(bytes));
        }
        for wrong in ["Zg", "Zh==", "Z g=", "Zg=a", "====", "-_-_"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
