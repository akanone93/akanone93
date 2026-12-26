// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module hides from its own database: keyed hashes to look a value up and sealed
//! texts that must be read again. The keys are handed in; none stands in code or database.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;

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
    #[must_use]
    pub fn hash(&self, label: &str, parts: &[&[u8]]) -> [u8; 32] {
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

    /// Seals a text for what these bytes name, such as a target by its ID; the result opens
    /// for nothing else.
    #[must_use]
    pub fn seal(&self, bound: impl AsRef<[u8]>, text: &[u8]) -> Option<Vec<u8>> {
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
    #[must_use]
    pub fn open(&self, bound: impl AsRef<[u8]>, sealed: &[u8]) -> Option<Vec<u8>> {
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
