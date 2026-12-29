// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stand-in for the bank's own sign-in: a person signs in with a challenge of PKCE and gets
//! a code, and the code with the right value gives the ID token once.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};

/// Base64 for web addresses, without padding.
fn url64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let (mut pool, mut bits) = (0_u32, 0_u32);
    let push = |out: &mut String, at: u32| {
        let at = usize::try_from(at & 63).unwrap_or(0);
        out.extend(SIGNS.get(at).copied().map(char::from));
    };
    for byte in bytes {
        pool = (pool << 8) | u32::from(*byte);
        bits = bits.saturating_add(8);
        while bits >= 6 {
            bits = bits.saturating_sub(6);
            push(&mut out, pool >> bits);
        }
    }
    if bits > 0 {
        push(&mut out, pool << 6_u32.saturating_sub(bits));
    }
    out
}

/// The bank: its key and the codes that it has given.
pub(crate) struct FakeBank {
    key: Option<EcdsaKeyPair>,
    codes: Mutex<BTreeMap<String, (String, String)>>,
}

impl Default for FakeBank {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeBank {
    /// A bank with a new key.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            key: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).ok(),
            codes: Mutex::new(BTreeMap::new()),
        }
    }

    /// Its public key for `ES256`.
    #[must_use]
    pub(crate) fn public_key(&self) -> Vec<u8> {
        let key = self.key.as_ref();
        key.map_or_else(Vec::new, |key| key.public_key().as_ref().to_vec())
    }

    /// The token of this header and these claims, both as JSON text, under its key.
    #[expect(
        clippy::disallowed_methods,
        reason = "a stand-in signs as the bank does; the kit source signs nothing"
    )]
    #[must_use]
    pub(crate) fn sign(&self, header: &str, claims: &str) -> String {
        let body = format!("{}.{}", url64(header.as_bytes()), url64(claims.as_bytes()));
        let key = self.key.as_ref();
        let signature = key.and_then(|key| key.sign(&SystemRandom::new(), body.as_bytes()).ok());
        let signature = signature.map_or_else(String::new, |s| url64(s.as_ref()));
        format!("{body}.{signature}")
    }

    /// A person has signed in: `code` will give this token to whoever has the value behind
    /// `challenge`.
    pub(crate) fn signed_in(&self, code: &str, challenge: &str, token: String) {
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        codes.insert(code.to_owned(), (challenge.to_owned(), token));
    }

    /// The token endpoint: once for a code, only with its value.
    #[must_use]
    pub(crate) fn answer(&self, code: &str, verifier: &str) -> Option<String> {
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        let (challenge, token) = codes.remove(code)?;
        let shown = url64(digest(&SHA256, verifier.as_bytes()).as_ref());
        (shown == challenge).then_some(token)
    }
}
