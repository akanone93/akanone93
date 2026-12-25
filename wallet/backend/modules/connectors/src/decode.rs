// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading the encoded forms of what is stored and received.

use kit_contract::{Value, Wire};
use kit_ids::MovementId;

use crate::fault::Fault;

/// A text of the contract from a column of the database.
pub(crate) fn parsed<T: Wire>(text: &str) -> Result<T, Fault> {
    T::accept(Value::String(text.to_owned())).map_err(|_| Fault::Damaged)
}

/// A movement number from a column of the database.
pub(crate) fn movement(text: &str) -> Result<MovementId, Fault> {
    parsed(text)
}

/// Standard base64, as the interface carries a statement.
pub(crate) fn unbase64(text: &str) -> Option<String> {
    String::from_utf8(unbase64_bytes(text)?).ok()
}

/// The bytes of a text in standard base64.
pub(crate) fn unbase64_bytes(text: &str) -> Option<Vec<u8>> {
    let (mut held, mut bits, mut bytes) = (0_u32, 0_u32, Vec::new());
    for sign in text.bytes().take_while(|sign| *sign != b'=') {
        let value = match sign {
            b'A'..=b'Z' => sign.wrapping_sub(b'A'),
            b'a'..=b'z' => sign.wrapping_sub(b'a').wrapping_add(26),
            b'0'..=b'9' => sign.wrapping_sub(b'0').wrapping_add(52),
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6 | u32::from(value)) & 0x3fff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            bytes.push(u8::try_from((held >> bits) & 0xff).ok()?);
        }
    }
    Some(bytes)
}

/// The bytes of a text in hexadecimal.
pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}
