// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keyed hashes and sealing. The keys are handed in; none stands in code or the database.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::{digest, hmac};
use kit_db::RowId;

use crate::fault::{DAMAGED, Fault};

/// The keys of the module.
pub struct Keys {
    hash: hmac::Key,
    seal: RandomizedNonceKey,
}

impl core::fmt::Debug for Keys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Keys(..)")
    }
}

impl Keys {
    /// The keys from two secrets of 32 bytes; nothing if a key cannot be made.
    #[must_use]
    pub fn new(hash: &[u8; 32], seal: &[u8; 32]) -> Option<Self> {
        Some(Self {
            hash: hmac::Key::new(hmac::HMAC_SHA256, hash),
            seal: RandomizedNonceKey::new(&AES_256_GCM, seal).ok()?,
        })
    }

    /// The keyed hash of the parts under a label; each part has its length in front.
    pub(crate) fn mark(&self, label: &str, parts: &[&[u8]]) -> [u8; 32] {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part);
        }
        let mut mark = [0; 32];
        for (to, from) in mark.iter_mut().zip(context.sign().as_ref()) {
            *to = *from;
        }
        mark
    }

    /// Seals content; the reference is bound to it, so it cannot be moved to another place.
    pub(crate) fn seal(&self, reference: &str, content: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut sealed = content.to_vec();
        let aad = Aad::from(reference.as_bytes());
        let nonce = self
            .seal
            .seal_in_place_append_tag(aad, &mut sealed)
            .map_err(|_| DAMAGED)?;
        let mut all = nonce.as_ref().to_vec();
        all.append(&mut sealed);
        Ok(all)
    }

    /// Opens what was sealed for this reference.
    pub(crate) fn open(&self, reference: &str, sealed: &[u8]) -> Result<Vec<u8>, Fault> {
        let (nonce, text) = sealed.split_at_checked(NONCE_LEN).ok_or(DAMAGED)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| DAMAGED)?;
        let mut text = text.to_vec();
        let aad = Aad::from(reference.as_bytes());
        let plain = self
            .seal
            .open_in_place(nonce, aad, &mut text)
            .map_err(|_| DAMAGED)?
            .len();
        text.truncate(plain);
        Ok(text)
    }
}

/// The SHA-256 of a content in lower-case hexadecimal.
pub(crate) fn sha256(content: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, content).as_ref())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The key of a row from a UUID as text.
pub(crate) fn uuid_row(text: &str) -> Option<RowId> {
    let digits: Vec<u32> = text
        .chars()
        .filter(|c| *c != '-')
        .map(|c| c.to_digit(16))
        .collect::<Option<_>>()?;
    let mut bytes = [0_u8; 16];
    if digits.len() != 32 {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(2)) {
        let value = pair.iter().fold(0, |all, d| all * 16_u32 + d);
        *byte = u8::try_from(value).ok()?;
    }
    Some(RowId::new(bytes))
}
