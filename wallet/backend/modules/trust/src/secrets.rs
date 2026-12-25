// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keyed hashes of the module and the stop code.

use core::fmt;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_ids::Random;

/// The key of this module for keyed hashes. It stands in no code, log or database.
pub struct Keys {
    hash: hmac::Key,
    /// For what a person wrote; derived from the same secret. `None` if the library took none.
    seal: Option<RandomizedNonceKey>,
}

impl Keys {
    /// From 32 secret bytes.
    #[must_use]
    pub fn new(secret: &[u8; 32]) -> Self {
        let hash = hmac::Key::new(hmac::HMAC_SHA256, secret);
        let derived = hmac::sign(&hash, b"seal");
        let seal = RandomizedNonceKey::new(&AES_256_GCM, derived.as_ref()).ok();
        Self { hash, seal }
    }

    /// The nonce and then the sealed text, bound to the row that `about` names.
    pub(crate) fn seal(&self, about: &str, text: &str) -> Option<Vec<u8>> {
        let mut sealed = text.as_bytes().to_vec();
        let key = self.seal.as_ref()?;
        let nonce = key
            .seal_in_place_append_tag(Aad::from(about.as_bytes()), &mut sealed)
            .ok()?;
        let mut all = nonce.as_ref().to_vec();
        all.append(&mut sealed);
        Some(all)
    }

    /// The text again; nothing if it was sealed for another row or changed.
    pub(crate) fn open(&self, about: &str, sealed: &[u8]) -> Option<String> {
        let (nonce, text) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = text.to_vec();
        let aad = Aad::from(about.as_bytes());
        let plain = self
            .seal
            .as_ref()?
            .open_in_place(nonce, aad, &mut text)
            .ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }

    /// Each use has a label and each part its length in front, so no two inputs give one input.
    pub(crate) fn mac(&self, label: &str, parts: &[&[u8]]) -> Vec<u8> {
        let mut context = hmac::Context::with_key(&self.hash);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part);
        }
        context.sign().as_ref().to_vec()
    }
}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Keys(..)")
    }
}

/// Compares two hashes in a time that does not depend on where they differ.
pub(crate) fn same(one: &[u8], other: &[u8]) -> bool {
    let differ = one
        .iter()
        .zip(other)
        .fold(0_u8, |all, (a, b)| all | (a ^ b));
    one.len() == other.len() && differ == 0
}

/// Eight digits without bias.
pub(crate) fn stop_code(random: &dyn Random) -> String {
    loop {
        let mut bytes = [0_u8; 4];
        random.fill(&mut bytes);
        let value = u32::from_be_bytes(bytes);
        if value < 4_200_000_000 {
            return format!("{:08}", value % 100_000_000);
        }
    }
}
