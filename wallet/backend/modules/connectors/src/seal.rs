// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An answer to an external system can name a person. It is kept only encrypted, with a key
//! derived from that of the cell and bound to its connector and message.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;

pub(crate) struct Sealer(Option<RandomizedNonceKey>);

impl Sealer {
    pub(crate) fn derived(cell: &hmac::Key) -> Self {
        let tag = hmac::sign(cell, b"connector callback answer v1");
        Self(RandomizedNonceKey::new(&AES_256_GCM, tag.as_ref()).ok())
    }

    pub(crate) fn seal(&self, to: &str, clear: &[u8]) -> Option<Vec<u8>> {
        let mut text = clear.to_vec();
        let key = self.0.as_ref()?;
        let nonce = key.seal_in_place_append_tag(Aad::from(to.as_bytes()), &mut text);
        let mut sealed = nonce.ok()?.as_ref().to_vec();
        sealed.append(&mut text);
        Some(sealed)
    }

    pub(crate) fn open(&self, to: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, text) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = text.to_vec();
        let key = self.0.as_ref()?;
        let clear = key.open_in_place(nonce, Aad::from(to.as_bytes()), &mut text);
        clear.ok().map(|clear| clear.to_vec())
    }
}
