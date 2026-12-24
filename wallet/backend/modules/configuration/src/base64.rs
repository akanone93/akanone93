// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64 of the standard alphabet, as the interface carries bytes.

use kit_contract::Base64;

use crate::module::{Stop, damaged};

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The bytes of a text; nothing for a sign outside the alphabet or bits left over.
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0_u32, 0_u32);
    for sign in text.trim_end_matches('=').bytes() {
        let value = SIGNS.iter().position(|s| *s == sign)?;
        bits = (bits << 6) | u32::try_from(value).ok()?;
        held = held.checked_add(6)?;
        if let Some(rest) = held.checked_sub(8) {
            held = rest;
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
            bits &= (1_u32 << held).wrapping_sub(1);
        }
    }
    (bits == 0 && held < 6).then_some(out)
}

pub(crate) fn encode(bytes: &[u8]) -> Result<Base64, Stop> {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let number = u32::from_be_bytes(word);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = usize::try_from((number >> shift) & 63).map_err(damaged)?;
            if place <= chunk.len() {
                out.push(char::from(*SIGNS.get(sign).ok_or_else(|| damaged(()))?));
            } else {
                out.push('=');
            }
        }
    }
    Base64::parse(&out).map_err(damaged)
}
