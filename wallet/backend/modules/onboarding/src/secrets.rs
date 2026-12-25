// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keyed hashes and sealed values. The keys are handed in; none stands in code, a log or the
//! database.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_db::Digest;

use crate::fault::Fault;

/// The keys of the module.
pub struct Secrets {
    hash: hmac::Key,
    seal: RandomizedNonceKey,
}

impl core::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Secrets")
    }
}

impl Secrets {
    /// The keys for hashing and sealing; nothing for a key that the cipher refuses.
    #[must_use]
    pub fn new(hash: &[u8; 32], seal: &[u8; 32]) -> Option<Self> {
        Some(Self {
            hash: hmac::Key::new(hmac::HMAC_SHA256, hash),
            seal: RandomizedNonceKey::new(&AES_256_GCM, seal).ok()?,
        })
    }

    /// The keyed hash of these parts for one use. Parts cannot run into each other.
    pub(crate) fn hash(&self, label: &str, parts: &[&[u8]]) -> Result<Digest, Fault> {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
            context.update(&length.to_be_bytes());
            context.update(part);
        }
        let tag = context.sign();
        let bytes = tag
            .as_ref()
            .try_into()
            .map_err(|_| Fault::Damaged("hash"))?;
        Ok(Digest::new(bytes))
    }

    /// Nonce and sealed bytes, bound to the row or use that `bound` names.
    pub(crate) fn seal(&self, bound: &str, plain: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut sealed = plain.to_vec();
        let aad = Aad::from(bound.as_bytes());
        let nonce = self
            .seal
            .seal_in_place_append_tag(aad, &mut sealed)
            .map_err(|_| Fault::Damaged("seal"))?;
        let mut out = nonce.as_ref().to_vec();
        out.append(&mut sealed);
        Ok(out)
    }

    pub(crate) fn open(&self, bound: &str, stored: &[u8]) -> Result<Vec<u8>, Fault> {
        let damaged = || Fault::Damaged("sealed value");
        let (nonce, text) = stored.split_at_checked(12).ok_or_else(damaged)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| damaged())?;
        let mut text = text.to_vec();
        let plain = self
            .seal
            .open_in_place(nonce, Aad::from(bound.as_bytes()), &mut text)
            .map_err(|_| damaged())?;
        Ok(plain.to_vec())
    }

    pub(crate) fn open_text(&self, bound: &str, stored: &[u8]) -> Result<String, Fault> {
        String::from_utf8(self.open(bound, stored)?).map_err(|_| Fault::Damaged("text"))
    }
}
