// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the guard from files that only it can read. Where the partition of a key service
//! exists, it takes this place behind the same trait (`GRD-043`).

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{Hash, Text, Word as _};
use wallet_door::Settings;
use wallet_guard::Signer;

/// The signing key, the key of the keyed hash and the key that seals.
pub(crate) struct Keys {
    kid: Text,
    signing: EcdsaKeyPair,
    hash: hmac::Key,
    seal: RandomizedNonceKey,
}

impl Keys {
    /// `signing_key <kid> <file, PKCS #8>`, `hash_key <file of 32 bytes>`,
    /// `seal_key <file of 32 bytes>`.
    pub(crate) fn read(settings: &mut Settings) -> Result<Self, String> {
        let secret = |settings: &Settings, file: &str| wallet_door::private(&settings.path(file));
        let line = settings.one("signing_key")?;
        let (kid, file) = line.split_once(' ').ok_or("settings: signing_key")?;
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let signing = EcdsaKeyPair::from_pkcs8(algorithm, &secret(settings, file)?);
        let file = settings.one("hash_key")?;
        let hash = secret(settings, &file)?;
        let file = settings.one("seal_key")?;
        let seal = RandomizedNonceKey::new(&AES_256_GCM, &secret(settings, &file)?);
        if hash.len() < 32 {
            return Err("settings: hash_key is too short".to_owned());
        }
        Ok(Self {
            kid: Text::read(kid).map_err(|_| "settings: signing_key")?,
            signing: signing.map_err(|_| "settings: signing_key")?,
            hash: hmac::Key::new(hmac::HMAC_SHA256, &hash),
            seal: seal.map_err(|_| "settings: seal_key")?,
        })
    }

    /// The public point.
    pub(crate) fn public(&self) -> Vec<u8> {
        self.signing.public_key().as_ref().to_vec()
    }
}

impl Signer for Keys {
    fn key_id(&self) -> &Text {
        &self.kid
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a signature takes its random values from the machine"
    )]
    fn sign(&self, bytes: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        let signed = self.signing.sign(&SystemRandom::new(), bytes).ok();
        std::future::ready(signed.map(|signature| signature.as_ref().to_vec()))
    }

    fn keyed(&self, value: &[u8]) -> impl Future<Output = Option<Hash>> + Send {
        let tag = hmac::sign(&self.hash, value);
        let hash = <[u8; 32]>::try_from(tag.as_ref()).ok().map(Hash::from);
        std::future::ready(hash)
    }

    fn seal(&self, clear: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        let mut bytes = clear.to_vec();
        let nonce = self.seal.seal_in_place_append_tag(Aad::empty(), &mut bytes);
        let sealed = nonce
            .ok()
            .map(|nonce| [nonce.as_ref().as_slice(), &bytes].concat());
        std::future::ready(sealed)
    }

    fn open(&self, sealed: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        let clear = sealed.split_first_chunk::<12>().and_then(|(nonce, rest)| {
            let mut bytes = rest.to_vec();
            let nonce = Nonce::assume_unique_for_key(*nonce);
            let clear = self.seal.open_in_place(nonce, Aad::empty(), &mut bytes);
            clear.ok().map(|clear| clear.to_vec())
        });
        std::future::ready(clear)
    }
}
