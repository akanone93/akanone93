// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The side of an owner of lists (`IDN-054`): the key with which it signs them and how often it
//! makes one. The program that holds the module runs the job; its database keeps the numbers in
//! one row, however many instances run.

use std::path::Path;
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};

/// How often an owner makes a list; a part refuses once the last one is 5 s old.
pub const PUBLISH_EVERY: Duration = Duration::from_secs(1);

/// The key of the lists of an owner.
pub struct ListSigner {
    key: EcdsaKeyPair,
    random: SystemRandom,
}

impl ListSigner {
    /// The key of the file `list-key` in the folder of keys, a P-256 key as PKCS#8.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "the signature takes the random source of the library"
    )]
    pub fn load(keys: &Path) -> Option<Self> {
        let document = std::fs::read(keys.join("list-key")).ok()?;
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &document).ok()?;
        Some(Self {
            key,
            random: SystemRandom::new(),
        })
    }

    /// The public key as every part installs it.
    #[must_use]
    pub fn public(&self) -> &[u8] {
        self.key.public_key().as_ref()
    }

    /// The signature over these bytes; nothing if it cannot be made.
    #[must_use]
    pub fn sign(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let signature = self.key.sign(&self.random, bytes).ok()?;
        Some(signature.as_ref().to_vec())
    }
}
