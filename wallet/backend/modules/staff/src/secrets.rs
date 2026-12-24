// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sealing of the personal values that the database keeps.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};

use crate::fault::Fault;

const NONCE: usize = 12;

/// The key that seals names, contacts and kept answers. It is handed in.
pub struct Secrets(RandomizedNonceKey);

impl core::fmt::Debug for Secrets {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str("Secrets(..)")
    }
}

impl Secrets {
    /// Secrets with this key of 32 bytes; nothing for a key of another length.
    #[must_use]
    pub fn new(key: &[u8]) -> Option<Self> {
        RandomizedNonceKey::new(&AES_256_GCM, key).ok().map(Self)
    }

    /// Seals a value for one place, so that it cannot be moved to another row or column.
    pub(crate) fn seal(&self, place: &[u8], clear: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut text = clear.to_vec();
        let nonce = self
            .0
            .seal_in_place_append_tag(Aad::from(place), &mut text)
            .map_err(|_| Fault::Damaged)?;
        Ok([nonce.as_ref().as_slice(), &text].concat())
    }

    pub(crate) fn open(&self, place: &[u8], sealed: &[u8]) -> Result<String, Fault> {
        let (nonce, text) = sealed.split_at_checked(NONCE).ok_or(Fault::Damaged)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Fault::Damaged)?;
        let mut text = text.to_vec();
        let clear = self
            .0
            .open_in_place(nonce, Aad::from(place), &mut text)
            .map_err(|_| Fault::Damaged)?;
        String::from_utf8(clear.to_vec()).map_err(|_| Fault::Damaged)
    }
}
