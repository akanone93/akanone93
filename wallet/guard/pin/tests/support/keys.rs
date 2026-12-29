// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A key service for tests, with keys in memory. It can be stopped, and it counts what it does.

#![allow(
    clippy::disallowed_methods,
    clippy::unused_async_trait_impl,
    clippy::arithmetic_side_effects,
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::missing_panics_doc,
    reason = "the test reads its surroundings and starts programs; the test double answers at once; small fixed numbers, and an overflow stops the test; each test program uses a part of the shared helpers; helpers shared between test files; a failed step stops the test; test helpers stop the test"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree};
use aws_lc_rs::hmac;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{Text, Word as _};
use rustls::crypto::aws_lc_rs::hpke::DH_KEM_P256_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::Hpke as _;
use wallet_pin::{KeyFault, KeyService};
use zeroize::Zeroizing;

pub const ENVELOPE_KEY: &str = "pin-envelope-1";
pub const VERIFIER_KEY: &str = "pin-verifier-1";
pub const LATER_VERIFIER_KEY: &str = "pin-verifier-2";
pub const PROOF_KEY: &str = "pin-proof-1";

/// How many further calls of one kind are answered; `u32::MAX` means all.
#[derive(Default)]
pub struct Counted {
    pub calls: AtomicU32,
    pub refused_from: AtomicU32,
}

impl Counted {
    fn answer(&self) -> Result<(), KeyFault> {
        let number = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let last = self.refused_from.load(Ordering::SeqCst);
        if last != 0 && number >= last {
            Err(KeyFault::NotAvailable)
        } else {
            Ok(())
        }
    }

    pub fn count(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// Stops answering now.
    pub fn stop(&self) {
        self.refused_from.store(1, Ordering::SeqCst);
    }

    pub fn start(&self) {
        self.refused_from.store(0, Ordering::SeqCst);
    }

    /// Answers so many further calls and then none.
    pub fn stop_after(&self, further: u32) {
        let first = self.count() + further + 1;
        self.refused_from.store(first, Ordering::SeqCst);
    }
}

pub struct Partition {
    envelope: PrivateKey,
    pub envelope_public: [u8; 65],
    proof: EcdsaKeyPair,
    pub proof_public: [u8; 65],
    pub agreed: Counted,
    pub hashed: Counted,
    pub signed: Counted,
}

/// The same partition can serve several instances.
#[derive(Clone)]
pub struct TestKeys(pub Arc<Partition>);

impl TestKeys {
    pub fn new() -> Self {
        let (public, private) = DH_KEM_P256_HKDF_SHA256_AES_256.generate_key_pair().unwrap();
        let proof = signer();
        Self(Arc::new(Partition {
            envelope: PrivateKey::from_private_key(&ECDH_P256, private.secret_bytes()).unwrap(),
            envelope_public: public.0.try_into().unwrap(),
            proof_public: public_of(&proof),
            proof,
            agreed: Counted::default(),
            hashed: Counted::default(),
            signed: Counted::default(),
        }))
    }
}

impl TestKeys {
    /// The private scalar of the envelope key, for a program that reads it from a file.
    pub fn envelope_secret(&self) -> Vec<u8> {
        use aws_lc_rs::encoding::{AsBigEndian as _, EcPrivateKeyBin};
        let bytes: EcPrivateKeyBin<'_> = self.0.envelope.as_be_bytes().unwrap();
        bytes.as_ref().to_vec()
    }
}

/// A new signing key on P-256.
pub fn signer() -> EcdsaKeyPair {
    EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap()
}

pub fn public_of(key: &EcdsaKeyPair) -> [u8; 65] {
    key.public_key().as_ref().try_into().unwrap()
}

pub fn sign(key: &EcdsaKeyPair, bytes: &[u8]) -> [u8; 64] {
    let signature = key.sign(&SystemRandom::new(), bytes).unwrap();
    signature.as_ref().try_into().unwrap()
}

impl KeyService for TestKeys {
    async fn agree(&self, key: &Text, point: &[u8; 65]) -> Result<Zeroizing<[u8; 32]>, KeyFault> {
        self.0.agreed.answer()?;
        assert_eq!(key.write(), ENVELOPE_KEY);
        let point = UnparsedPublicKey::new(&ECDH_P256, point);
        agree(&self.0.envelope, point, KeyFault::Refused, |common| {
            Ok(Zeroizing::new(common.try_into().unwrap()))
        })
    }

    async fn keyed_hash(&self, key: &Text, input: &[u8]) -> Result<[u8; 32], KeyFault> {
        self.0.hashed.answer()?;
        assert!([VERIFIER_KEY, LATER_VERIFIER_KEY].contains(&key.as_str()));
        let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_str().as_bytes());
        Ok(hmac::sign(&key, input).as_ref().try_into().unwrap())
    }

    async fn sign(&self, key: &Text, bytes: &[u8]) -> Result<[u8; 64], KeyFault> {
        self.0.signed.answer()?;
        assert_eq!(key.write(), PROOF_KEY);
        Ok(sign(&self.0.proof, bytes))
    }
}
