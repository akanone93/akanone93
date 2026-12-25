// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the module: values are sealed for their own message, content and numbers are
//! looked up by a keyed hash.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_class::Purpose;
use kit_contract::{PersonalText, Wire};
use kit_db::RowId;
use serde_json::Value;

use crate::{Fault, MessageValue};

/// The purpose for which the module reads personal values: sending the message.
struct Sending;

impl Purpose for Sending {
    fn name(&self) -> &'static str {
        "message.Send"
    }
}

/// The text of a personal value.
pub(crate) fn text(value: &PersonalText) -> String {
    value.reveal_for(&Sending).clone()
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

    /// Each use has a label and each part its length in front.
    pub(crate) fn hash(&self, label: &str, parts: &[&str]) -> Vec<u8> {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part.as_bytes());
        }
        context.sign().as_ref().to_vec()
    }

    pub(crate) fn seal(&self, id: RowId, values: &[MessageValue]) -> Result<Vec<u8>, Fault> {
        let written: Vec<Value> = values.iter().map(Wire::write).collect();
        self.seal_bytes(id, Value::from(written).to_string().into_bytes())
    }

    /// Seals for one row: what is moved to another row does not open.
    pub(crate) fn seal_bytes(&self, id: RowId, mut sealed: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let aad = Aad::from(*id.as_bytes());
        let nonce = self
            .seal
            .seal_in_place_append_tag(aad, &mut sealed)
            .map_err(|_| Fault::Damaged("seal"))?;
        let mut stored = nonce.as_ref().to_vec();
        stored.append(&mut sealed);
        Ok(stored)
    }

    pub(crate) fn open_bytes(&self, id: RowId, stored: &[u8]) -> Result<Vec<u8>, Fault> {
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

    pub(crate) fn open(&self, id: RowId, stored: &[u8]) -> Result<Vec<MessageValue>, Fault> {
        let damaged = || Fault::Damaged("values");
        let plain = self.open_bytes(id, stored)?;
        let value: Value = serde_json::from_slice(&plain).map_err(|_| damaged())?;
        Vec::<MessageValue>::accept(value).map_err(|_| damaged())
    }
}
