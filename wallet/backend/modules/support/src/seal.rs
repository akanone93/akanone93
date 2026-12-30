// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the module. A text or a file is sealed for its own row; the content of a
//! request is kept only as a keyed hash.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_class::Purpose;
use kit_contract::{PersonalNote, PersonalText};
use kit_db::RowId;

use crate::fault::Fault;

/// The purpose for which the module reads personal text: keeping and passing on the message.
struct Keeping;

impl Purpose for Keeping {
    fn name(&self) -> &'static str {
        "support.SendMessage"
    }
}

/// The words of a personal text.
pub(crate) fn reveal(text: &PersonalText) -> &str {
    text.reveal_for(&Keeping)
}

/// The words of a note.
pub(crate) fn note_text(note: &PersonalNote) -> &str {
    reveal(note.text())
}

/// The two keys, handed in by the program.
pub struct Keys {
    hash: hmac::Key,
    seal: RandomizedNonceKey,
}

impl core::fmt::Debug for Keys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Keys")
    }
}

impl Keys {
    /// Reads the keys; nothing if the library refuses one.
    #[must_use]
    pub fn new(hash: &[u8; 32], seal: &[u8; 32]) -> Option<Self> {
        Some(Self {
            hash: hmac::Key::new(hmac::HMAC_SHA256, hash),
            seal: RandomizedNonceKey::new(&AES_256_GCM, seal).ok()?,
        })
    }

    pub(crate) fn hash(&self, content: &str) -> Vec<u8> {
        hmac::sign(&self.hash, content.as_bytes()).as_ref().to_vec()
    }

    /// Seals for one row: what is moved to another row does not open.
    pub(crate) fn seal(&self, id: RowId, plain: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut sealed = plain.to_vec();
        let aad = Aad::from(*id.as_bytes());
        let nonce = self
            .seal
            .seal_in_place_append_tag(aad, &mut sealed)
            .map_err(|_| Fault::Damaged("seal"))?;
        let mut stored = nonce.as_ref().to_vec();
        stored.append(&mut sealed);
        Ok(stored)
    }

    pub(crate) fn open(&self, id: RowId, stored: &[u8]) -> Result<Vec<u8>, Fault> {
        let damaged = || Fault::Damaged("sealed");
        let (nonce, sealed) = stored.split_at_checked(NONCE_LEN).ok_or_else(damaged)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| damaged())?;
        let mut text = sealed.to_vec();
        let aad = Aad::from(*id.as_bytes());
        let plain = self
            .seal
            .open_in_place(nonce, aad, &mut text)
            .map_err(|_| damaged())?;
        Ok(plain.to_vec())
    }

    pub(crate) fn open_text(&self, id: RowId, stored: &[u8]) -> Result<String, Fault> {
        String::from_utf8(self.open(id, stored)?).map_err(|_| Fault::Damaged("text"))
    }
}
