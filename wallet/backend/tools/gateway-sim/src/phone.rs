// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The runtime on the phone: its key and the sealing of a call, with the sending side of HPKE.

use crate::sure::{Sure as _, system};
use api::hpke::{AES_256, Schedule, kem_secret};
use api::sealed::{AnswerKey, INFO, Inner, VERSION, bound, key_id, padded};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};

/// The signing key of a phone.
pub struct Phone(EcdsaKeyPair);

impl Default for Phone {
    fn default() -> Self {
        Self::new()
    }
}

impl Phone {
    /// A phone with a fresh key.
    #[must_use]
    pub fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).sure())
    }

    /// The public key, 65 bytes.
    #[must_use]
    pub fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    /// ES256 over these bytes.
    #[must_use]
    pub fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signed = self.0.sign(&system(), bytes).sure();
        signed.as_ref().to_vec()
    }
}

/// Seals a call to a channel key for a cell, and returns the key of its answer.
#[must_use]
pub fn seal(channel: &[u8], cell: &str, inner: &Inner) -> (Vec<u8>, AnswerKey) {
    let fresh = PrivateKey::generate(&ECDH_P256).sure();
    let enc = fresh.compute_public_key().sure();
    let other = UnparsedPublicKey::new(&ECDH_P256, channel);
    let shared = agree(&fresh, other, (), |dh| {
        kem_secret(dh, enc.as_ref(), channel).ok_or(())
    })
    .sure();
    let schedule = Schedule::new(&shared, INFO, AES_256, 32).sure();
    let mut plain = inner.write();
    plain.resize(padded(plain.len()), 0);
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &schedule.key).sure());
    let nonce = Nonce::assume_unique_for_key(schedule.nonce);
    key.seal_in_place_append_tag(nonce, Aad::from(bound(cell, "call")), &mut plain)
        .sure();
    let sealed = [&[VERSION][..], &key_id(channel), enc.as_ref(), &plain].concat();
    (sealed, AnswerKey::new(&schedule, cell).sure())
}
