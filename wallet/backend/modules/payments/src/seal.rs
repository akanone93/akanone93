// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The token of a prepaid purchase at rest (§2.5): sealed with AES-256-GCM, and it opens
//! only for the purchase it was sealed for.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};

use crate::fault::Fault;

pub(crate) struct Seal([u8; 32]);

impl Seal {
    pub(crate) fn new(key: &[u8; 32]) -> Self {
        Self(*key)
    }

    fn key(&self) -> Result<RandomizedNonceKey, Fault> {
        RandomizedNonceKey::new(&AES_256_GCM, &self.0).map_err(|_| Fault::Damaged("key"))
    }

    pub(crate) fn seal(&self, place: &[u8], text: &str) -> Result<Vec<u8>, Fault> {
        let mut sealed = text.as_bytes().to_vec();
        let nonce = self
            .key()?
            .seal_in_place_append_tag(Aad::from(place), &mut sealed)
            .map_err(|_| Fault::Damaged("seal"))?;
        let mut all = nonce.as_ref().to_vec();
        all.append(&mut sealed);
        Ok(all)
    }

    pub(crate) fn open(&self, place: &[u8], sealed: &[u8]) -> Result<String, Fault> {
        let (nonce, text) = sealed
            .split_at_checked(12)
            .ok_or(Fault::Damaged("sealed"))?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Fault::Damaged("nonce"))?;
        let mut text = text.to_vec();
        let plain = self
            .key()?
            .open_in_place(nonce, Aad::from(place), &mut text)
            .map_err(|_| Fault::Damaged("sealed"))?;
        let plain = core::str::from_utf8(plain).map_err(|_| Fault::Damaged("sealed"))?;
        Ok(plain.to_owned())
    }
}
