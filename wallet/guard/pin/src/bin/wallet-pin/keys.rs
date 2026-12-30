// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the service from files that only it can read. Where a key service of the
//! installation exists, it takes this place behind the same trait.

use std::collections::BTreeMap;
use std::path::Path;

use aws_lc_rs::agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree};
use aws_lc_rs::hmac;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use proofs::{Text, Word as _};
use wallet_pin::{KeyFault, KeyService};
use zeroize::Zeroizing;

/// The keys by their names.
#[derive(Default)]
pub(crate) struct Keys {
    envelope: BTreeMap<String, PrivateKey>,
    verifier: BTreeMap<String, hmac::Key>,
    proof: Option<(String, EcdsaKeyPair)>,
}

fn secret(path: &Path) -> Option<Zeroizing<Vec<u8>>> {
    wallet_door::private(path).ok().map(Zeroizing::new)
}

impl Keys {
    /// A private scalar of 32 bytes; gives the public point.
    pub(crate) fn add_envelope(&mut self, kid: &Text, path: &Path) -> Option<[u8; 65]> {
        let key = PrivateKey::from_private_key(&ECDH_P256, &secret(path)?).ok()?;
        let public = key.compute_public_key().ok()?.as_ref().try_into().ok()?;
        self.envelope.insert(kid.write(), key);
        Some(public)
    }

    /// 32 random bytes or more.
    pub(crate) fn add_verifier(&mut self, kid: &Text, path: &Path) -> Option<()> {
        let bytes = secret(path)?;
        let key = (bytes.len() >= 32).then(|| hmac::Key::new(hmac::HMAC_SHA256, &bytes))?;
        self.verifier.insert(kid.write(), key);
        Some(())
    }

    /// PKCS #8.
    pub(crate) fn set_proof(&mut self, kid: &Text, path: &Path) -> Option<()> {
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let key = EcdsaKeyPair::from_pkcs8(algorithm, &secret(path)?).ok()?;
        self.proof = Some((kid.write(), key));
        Some(())
    }
}

impl KeyService for Keys {
    fn agree(
        &self,
        key: &Text,
        point: &[u8; 65],
    ) -> impl Future<Output = Result<Zeroizing<[u8; 32]>, KeyFault>> + Send {
        let own = self.envelope.get(&key.write());
        let point = UnparsedPublicKey::new(&ECDH_P256, point);
        let common = own.ok_or(KeyFault::NotAvailable).and_then(|own| {
            agree(own, point, KeyFault::Refused, |common| {
                let common = common.try_into().map_err(|_| KeyFault::Refused)?;
                Ok(Zeroizing::new(common))
            })
        });
        std::future::ready(common)
    }

    fn keyed_hash(
        &self,
        key: &Text,
        input: &[u8],
    ) -> impl Future<Output = Result<[u8; 32], KeyFault>> + Send {
        let hash = self.verifier.get(&key.write()).and_then(|own| {
            let tag = hmac::sign(own, input);
            tag.as_ref().try_into().ok()
        });
        std::future::ready(hash.ok_or(KeyFault::NotAvailable))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a signature takes its random values from the machine"
    )]
    fn sign(
        &self,
        key: &Text,
        bytes: &[u8],
    ) -> impl Future<Output = Result<[u8; 64], KeyFault>> + Send {
        let own = self.proof.as_ref().filter(|own| own.0 == key.write());
        let signed = own.and_then(|own| {
            let signature = own.1.sign(&SystemRandom::new(), bytes).ok()?;
            signature.as_ref().try_into().ok()
        });
        std::future::ready(signed.ok_or(KeyFault::NotAvailable))
    }
}
