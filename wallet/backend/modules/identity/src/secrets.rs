// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module hides from its own database: keyed hashes of numbers, codes and proofs,
//! sealed phone numbers, new codes, and the reading of bytes in Base64.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_contract::Base64;
use kit_ids::Random;

/// The two secret keys of the module, which its database never sees.
pub struct Secrets {
    hash: hmac::Key,
    seal: RandomizedNonceKey,
}

impl Secrets {
    /// Takes both keys, 32 bytes each, from the key store of the program. Nothing for a key
    /// that the cipher refuses.
    #[must_use]
    pub fn new(hash_key: &[u8; 32], seal_key: &[u8; 32]) -> Option<Self> {
        Some(Self {
            hash: hmac::Key::new(hmac::HMAC_SHA256, hash_key),
            seal: RandomizedNonceKey::new(&AES_256_GCM, seal_key).ok()?,
        })
    }

    /// The keyed hash of these parts for one use. Parts cannot run into each other.
    pub(crate) fn hash(&self, label: &str, parts: &[&[u8]]) -> [u8; 32] {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part);
        }
        let mut out = [0_u8; 32];
        for (to, from) in out.iter_mut().zip(context.sign().as_ref()) {
            *to = *from;
        }
        out
    }

    /// Seals a text for what these bytes name, such as a sign-in by its ID; the result opens
    /// for nothing else.
    pub(crate) fn seal(&self, bound: impl AsRef<[u8]>, text: &[u8]) -> Option<Vec<u8>> {
        let mut sealed = text.to_vec();
        let nonce = self
            .seal
            .seal_in_place_append_tag(Aad::from(bound), &mut sealed)
            .ok()?;
        let mut out = nonce.as_ref().to_vec();
        out.append(&mut sealed);
        Some(out)
    }

    /// Opens what [`Secrets::seal`] made for the same bytes.
    pub(crate) fn open(&self, bound: impl AsRef<[u8]>, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, rest) = sealed.split_at_checked(12)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = rest.to_vec();
        let length = self
            .seal
            .open_in_place(nonce, Aad::from(bound), &mut text)
            .ok()?
            .len();
        text.truncate(length);
        Some(text)
    }
}

/// Bytes in lower-case hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 16] = b"0123456789abcdef";
    let nibbles = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    nibbles
        .filter_map(|nibble| SIGNS.get(usize::from(nibble)).copied())
        .map(char::from)
        .collect()
}

/// The bytes of 64 hexadecimal digits; nothing for every other text.
pub(crate) fn bytes_of(text: &str) -> Option<[u8; 32]> {
    let mut out = [0_u8; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (to, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *to = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// Whether two hashes are equal, in a time that does not depend on where they differ.
pub(crate) fn same(left: &[u8], right: &[u8]) -> bool {
    let differences = left
        .iter()
        .zip(right)
        .fold(0_u8, |all, (a, b)| all | (a ^ b));
    left.len() == right.len() && differences == 0
}

/// A code of six digits, every value equally likely.
pub(crate) fn new_code(random: &dyn Random) -> String {
    loop {
        let mut bytes = [0_u8; 4];
        random.fill(&mut bytes);
        let value = u32::from_be_bytes(bytes);
        // Values above the last whole million would favour small codes.
        if value < 4_294_000_000 {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

/// Base64 with padding.
#[must_use]
pub fn to_base64(bytes: &[u8]) -> Option<Base64> {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for (at, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = usize::try_from((pool >> shift) & 63).ok()?;
            let sign = *SIGNS.get(sign)?;
            out.push(if at <= chunk.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    Base64::parse(&out).ok()
}

/// Reads Base64 with padding in its one right spelling; nothing for every other text.
/// Base64 for web addresses, without padding.
pub(crate) fn url64(bytes: &[u8]) -> Option<String> {
    let text = to_base64(bytes)?;
    let text = text.as_str().trim_end_matches('=');
    Some(text.replace('+', "-").replace('/', "_"))
}

pub(crate) fn base64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let padding = bytes.iter().rev().take_while(|b| **b == b'=').count();
    if padding > 2 {
        return None;
    }
    let body = bytes.get(..bytes.len().checked_sub(padding)?)?;
    let mut out = Vec::with_capacity(body.len());
    let (mut pool, mut bits) = (0_u32, 0_u32);
    for byte in body {
        let value = match byte {
            b'A'..=b'Z' => byte.checked_sub(b'A'),
            b'a'..=b'z' => byte.checked_sub(b'a').and_then(|v| v.checked_add(26)),
            b'0'..=b'9' => byte.checked_sub(b'0').and_then(|v| v.checked_add(52)),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }?;
        pool = ((pool & 0x3f) << 6) | u32::from(value);
        bits = bits.checked_add(6)?;
        if let Some(rest) = bits.checked_sub(8) {
            out.push(u8::try_from((pool >> rest) & 0xff).ok()?);
            pool &= (1_u32 << rest).checked_sub(1)?;
            bits = rest;
        }
    }
    (pool == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::{base64, same};

    #[test]
    fn base64_has_one_spelling() {
        assert_eq!(base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64("aGVsbA=="), Some(b"hell".to_vec()));
        assert_eq!(base64(""), Some(Vec::new()));
        for wrong in ["aGVsbG8", "aGVsbG9=", "a===", "aGV sbG8", "aGVsbG8=aGVs"] {
            assert_eq!(base64(wrong), None, "{wrong}");
        }
        assert!(same(b"ab", b"ab"));
        assert!(!same(b"ab", b"a"));
        assert!(!same(b"ab", b"ac"));
    }
}
