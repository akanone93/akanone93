// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The receiving side of HPKE (RFC 9180, base mode) for one suite: DHKEM(P-256, HKDF-SHA256),
//! HKDF-SHA256, AES-256-GCM.
//!
//! The private key never leaves the key service, which does the key agreement. No library takes
//! the result of an agreement as its input, so the derivation stands here, on the HMAC and the
//! cipher of `aws-lc-rs`. The tests seal with an independent implementation.

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::hmac::{self, HMAC_SHA256};
use zeroize::Zeroizing;

const KEM: &[u8] = b"KEM\x00\x10";
const HPKE: &[u8] = b"HPKE\x00\x10\x00\x01\x00\x02";
/// Length of the tag at the end of a sealed text.
const TAG: usize = 16;

/// What an envelope brings and what it must be bound to.
pub(super) struct Sealed<'a> {
    /// The encapsulated key.
    pub(super) point: &'a [u8; 65],
    /// The public key of the receiver.
    pub(super) receiver: &'a [u8; 65],
    /// The purpose of the seal.
    pub(super) info: &'a [u8],
    /// The readable members.
    pub(super) bound: &'a [u8],
}

impl Sealed<'_> {
    /// Opens the text in its own buffer and gives the part before the tag. Nothing is given if
    /// one bit was changed.
    pub(super) fn open<'t>(&self, agreed: &[u8; 32], text: &'t mut [u8]) -> Option<&'t [u8]> {
        let secret = self.shared_secret(agreed);
        let prior = extract(HPKE, &[], b"psk_id_hash", &[]);
        let info = extract(HPKE, &[], b"info_hash", self.info);
        let context = [&[0], prior.as_slice(), info.as_slice()].concat();
        let secret = extract(HPKE, secret.as_slice(), b"secret", &[]);
        let key: Zeroizing<[u8; 32]> = expand(HPKE, &secret, b"key", &context);
        let nonce: Zeroizing<[u8; 12]> = expand(HPKE, &secret, b"base_nonce", &context);
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key.as_slice()).ok()?);
        let length = text.len().checked_sub(TAG)?;
        key.open_in_place(
            Nonce::assume_unique_for_key(*nonce),
            Aad::from(self.bound),
            text,
        )
        .ok()?;
        text.get(..length)
    }

    fn shared_secret(&self, agreed: &[u8; 32]) -> Zeroizing<[u8; 32]> {
        let context = [self.point.as_slice(), self.receiver].concat();
        let key = extract(KEM, &[], b"eae_prk", agreed);
        expand(KEM, &key, b"shared_secret", &context)
    }
}

/// `LabeledExtract`.
fn extract(suite: &[u8], salt: &[u8], label: &[u8], input: &[u8]) -> Zeroizing<[u8; 32]> {
    // HMAC fills a short key with zeros, so an empty salt is the salt of 32 zeros.
    keyed_hash(salt, &[b"HPKE-v1", suite, label, input])
}

/// `LabeledExpand` for at most one block of the hash.
fn expand<const N: usize>(
    suite: &[u8],
    key: &[u8; 32],
    label: &[u8],
    info: &[u8],
) -> Zeroizing<[u8; N]> {
    const { assert!(N <= 32) };
    let length = u16::try_from(N).unwrap_or(u16::MAX).to_be_bytes();
    let block = keyed_hash(key, &[&length, b"HPKE-v1", suite, label, info, &[1]]);
    let mut part = Zeroizing::new([0; N]);
    for (to, from) in part.iter_mut().zip(block.iter()) {
        *to = *from;
    }
    part
}

fn keyed_hash(key: &[u8], parts: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut context = hmac::Context::with_key(&hmac::Key::new(HMAC_SHA256, key));
    for part in parts {
        context.update(part);
    }
    let mut hash = Zeroizing::new([0; 32]);
    for (to, from) in hash.iter_mut().zip(context.sign().as_ref()) {
        *to = *from;
    }
    hash
}
