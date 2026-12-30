// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keyed hashes, sealed values and page marks. Keys are handed in and stored nowhere.

use core::fmt::Write as _;

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;

use crate::fault::Fault;

/// The two keys of the module.
pub struct Keys {
    hash: hmac::Key,
    seal: [u8; 32],
}

impl core::fmt::Debug for Keys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Keys")
    }
}

impl Keys {
    /// From two different keys of 32 bytes.
    #[must_use]
    pub fn new(hash: &[u8; 32], seal: &[u8; 32]) -> Self {
        Self {
            hash: hmac::Key::new(hmac::HMAC_SHA256, hash),
            seal: *seal,
        }
    }

    /// A keyed hash for one use; each part has its length in front.
    pub(crate) fn hash(&self, label: &str, parts: &[&[u8]]) -> Vec<u8> {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part);
        }
        context.sign().as_ref().to_vec()
    }

    fn key(&self) -> Result<RandomizedNonceKey, Fault> {
        RandomizedNonceKey::new(&AES_256_GCM, &self.seal).map_err(|_| Fault::Damaged("key"))
    }

    /// Seals a text so that it opens only with the same `place`.
    pub(crate) fn seal(&self, place: &str, text: &str) -> Result<Vec<u8>, Fault> {
        self.seal_bytes(place, text.as_bytes())
    }

    /// Seals bytes so that they open only with the same `place`.
    pub(crate) fn seal_bytes(&self, place: &str, bytes: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut sealed = bytes.to_vec();
        let nonce = self
            .key()?
            .seal_in_place_append_tag(Aad::from(place.as_bytes()), &mut sealed)
            .map_err(|_| Fault::Damaged("seal"))?;
        let mut all = nonce.as_ref().to_vec();
        all.append(&mut sealed);
        Ok(all)
    }

    pub(crate) fn open(&self, place: &str, sealed: &[u8]) -> Result<String, Fault> {
        let plain = self.open_bytes(place, sealed)?;
        String::from_utf8(plain).map_err(|_| Fault::Damaged("sealed"))
    }

    pub(crate) fn open_bytes(&self, place: &str, sealed: &[u8]) -> Result<Vec<u8>, Fault> {
        let (nonce, text) = sealed
            .split_at_checked(12)
            .ok_or(Fault::Damaged("sealed"))?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Fault::Damaged("nonce"))?;
        let mut text = text.to_vec();
        let plain = self
            .key()?
            .open_in_place(nonce, Aad::from(place.as_bytes()), &mut text)
            .map_err(|_| Fault::Damaged("sealed"))?;
        Ok(plain.to_vec())
    }

    /// A page mark that holds `body` and is good only for the same `scope`.
    pub(crate) fn mark(&self, scope: &str, body: &str) -> String {
        let mac = self.hash("page", &[scope.as_bytes(), body.as_bytes()]);
        format!("{body}~{}", hex(mac.get(..16).unwrap_or_default()))
    }

    /// The body of a mark of this scope.
    pub(crate) fn read_mark<'a>(&self, scope: &str, mark: &'a str) -> Result<&'a str, Fault> {
        let (body, _) = mark.rsplit_once('~').ok_or(Fault::invalid("page_token"))?;
        let wanted = self.mark(scope, body);
        let same = wanted.len() == mark.len()
            && wanted
                .bytes()
                .zip(mark.bytes())
                .fold(0_u8, |all, (a, b)| all | (a ^ b))
                == 0;
        same.then_some(body).ok_or(Fault::invalid("page_token"))
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        // Writing into a string does not fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, Fault> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| {
            let pair = core::str::from_utf8(pair).ok().filter(|p| p.len() == 2);
            pair.and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or(Fault::Damaged("hex"))
        })
        .collect()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding; `url` uses `-` and `_` and no padding.
pub(crate) fn base64(bytes: &[u8], url: bool) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let word = u32::from_be_bytes(word);
        for place in 0..4_u32 {
            if usize::try_from(place).is_ok_and(|p| p <= chunk.len()) {
                let six = (word >> 18_u32.saturating_sub(place.saturating_mul(6))) & 63;
                let digit = usize::try_from(six).ok().and_then(|six| BASE64.get(six));
                let digit = char::from(digit.copied().unwrap_or(b'A'));
                out.push(match digit {
                    '+' if url => '-',
                    '/' if url => '_',
                    other => other,
                });
            } else if !url {
                out.push('=');
            }
        }
    }
    out
}
