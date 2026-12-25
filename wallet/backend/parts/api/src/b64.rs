// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64url without padding, in its one form.

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The text of these bytes.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut held = 0_u32;
    let mut bits = 0_u32;
    for byte in bytes {
        held = (held << 8 | u32::from(*byte)) & 0x00ff_ffff;
        bits = bits.saturating_add(8);
        while bits >= 6 {
            bits = bits.saturating_sub(6);
            out.extend(letter(held >> bits));
        }
    }
    if bits > 0 {
        out.extend(letter(held << 6_u32.saturating_sub(bits)));
    }
    out
}

fn letter(value: u32) -> Option<char> {
    let index = usize::try_from(value & 63).ok()?;
    LETTERS.get(index).map(|letter| char::from(*letter))
}

/// The bytes of a text; nothing for any other form, also for spare bits that are not zero.
#[must_use]
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut held = 0_u32;
    let mut bits = 0_u32;
    for byte in text.bytes() {
        let value = LETTERS.iter().position(|letter| *letter == byte)?;
        held = (held << 6 | u32::try_from(value).ok()?) & 0x00ff_ffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from((held >> bits) & 0xff).ok()?);
        }
    }
    let spare = held & (1_u32 << bits).saturating_sub(1);
    (bits < 6 && spare == 0).then_some(out)
}
