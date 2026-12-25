// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sealing of the personal values that the database keeps.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;

use crate::fault::Fault;

const NONCE: usize = 12;

/// The key that seals names, contacts, reasons and kept answers. It is handed in.
pub struct Secrets {
    seal: RandomizedNonceKey,
    /// For a value that is only compared; derived from the key under a label of its own.
    mark: hmac::Key,
}

impl core::fmt::Debug for Secrets {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str("Secrets(..)")
    }
}

impl Secrets {
    /// Secrets with this key of 32 bytes; nothing for a key of another length.
    #[must_use]
    pub fn new(key: &[u8]) -> Option<Self> {
        let seal = RandomizedNonceKey::new(&AES_256_GCM, key).ok()?;
        let root = hmac::Key::new(hmac::HMAC_SHA256, key);
        let derived = hmac::sign(&root, b"wallet staff mark");
        let mark = hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref());
        Some(Self { seal, mark })
    }

    /// The keyed hash of a value in one place, to compare it without keeping it in clear. The
    /// place has a fixed length for its use.
    pub(crate) fn mark(&self, place: &[u8], clear: &[u8]) -> Vec<u8> {
        hmac::sign(&self.mark, &[place, clear].concat())
            .as_ref()
            .to_vec()
    }

    /// Seals a value for one place, so that it cannot be moved to another row or column.
    pub(crate) fn seal(&self, place: &[u8], clear: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut text = clear.to_vec();
        let nonce = self
            .seal
            .seal_in_place_append_tag(Aad::from(place), &mut text)
            .map_err(|_| Fault::Damaged)?;
        Ok([nonce.as_ref().as_slice(), &text].concat())
    }

    pub(crate) fn open(&self, place: &[u8], sealed: &[u8]) -> Result<String, Fault> {
        let (nonce, text) = sealed.split_at_checked(NONCE).ok_or(Fault::Damaged)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Fault::Damaged)?;
        let mut text = text.to_vec();
        let clear = self
            .seal
            .open_in_place(nonce, Aad::from(place), &mut text)
            .map_err(|_| Fault::Damaged)?;
        String::from_utf8(clear.to_vec()).map_err(|_| Fault::Damaged)
    }
}
