// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signatures of the servers of companies, shops and partners.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_request::from_base64;

/// The length of a point of P-256 that is not compressed.
const POINT: usize = 65;

/// Whether the text was signed with the private half of this key, a point of P-256 in base64.
/// A key of any other form has signed nothing.
pub(crate) fn p256(public_key: &str, text: &str, signature: &[u8]) -> bool {
    let point = from_base64(public_key).filter(|point| point.len() == POINT);
    point.is_some_and(|point| {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point)
            .verify(text.as_bytes(), signature)
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::disallowed_methods,
        reason = "a failed step stops the test; a key of the test alone"
    )]

    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};

    use super::*;

    fn base64(bytes: &[u8]) -> String {
        let text = kit_request::to_base64url(bytes);
        text.replace('-', "+").replace('_', "/")
    }

    // Verifies: BUS-100.
    #[test]
    fn only_the_key_of_the_company_has_signed() {
        let random = SystemRandom::new();
        let pair = || EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        let (own, other) = (pair(), pair());
        let signed = own.sign(&random, b"pay").unwrap();
        let key = base64(own.public_key().as_ref());
        assert!(p256(&key, "pay", signed.as_ref()));
        assert!(!p256(&key, "pay more", signed.as_ref()));
        assert!(!p256(
            &base64(other.public_key().as_ref()),
            "pay",
            signed.as_ref()
        ));
        assert!(!p256("", "pay", signed.as_ref()));
        assert!(!p256(&key, "pay", &[0; 64]));
    }
}
