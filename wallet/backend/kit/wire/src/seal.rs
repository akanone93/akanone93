// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bytes that only one receiver can open, with HPKE (RFC 9180) in base mode: DHKEM(X25519,
//! HKDF-SHA256), HKDF-SHA256 and AES-256-GCM. What they are for is bound to them, so that they
//! open in no other place.

use rustls::crypto::aws_lc_rs::hpke::DH_KEM_X25519_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::{EncapsulatedSecret, Hpke as _, HpkePrivateKey, HpkePublicKey};

/// The length of the point of the exchange, which stands before the sealed text.
const POINT: usize = 32;

/// Seals `content` for the receiver, for the use `info` and bound to `place`.
#[must_use]
pub fn seal(receiver: &[u8; 32], info: &[u8], place: &[u8], content: &[u8]) -> Option<Vec<u8>> {
    let public = HpkePublicKey(receiver.to_vec());
    let (point, sealed) = DH_KEM_X25519_HKDF_SHA256_AES_256
        .seal(info, place, content, &public)
        .ok()?;
    Some([point.0, sealed].concat())
}

/// Opens what [`seal`] made; nothing for another key, use or place, or for changed bytes.
#[must_use]
pub fn open(private: &[u8; 32], info: &[u8], place: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (point, text) = sealed.split_at_checked(POINT)?;
    let point = EncapsulatedSecret(point.to_vec());
    let secret = HpkePrivateKey::from(private.to_vec());
    DH_KEM_X25519_HKDF_SHA256_AES_256
        .open(&point, info, place, text, &secret)
        .ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    #[test]
    fn it_opens_only_for_the_receiver_in_its_place() {
        let pair = || {
            let pair = DH_KEM_X25519_HKDF_SHA256_AES_256.generate_key_pair();
            let (public, private) = pair.unwrap();
            let private: [u8; 32] = private.secret_bytes().try_into().unwrap();
            (<[u8; 32]>::try_from(public.0).unwrap(), private)
        };
        let ((public, private), (_, other)) = (pair(), pair());
        let sealed = seal(&public, b"use", b"place", b"content").unwrap();
        assert_eq!(
            open(&private, b"use", b"place", &sealed).unwrap(),
            b"content"
        );
        assert!(open(&other, b"use", b"place", &sealed).is_none());
        assert!(open(&private, b"other", b"place", &sealed).is_none());
        assert!(open(&private, b"use", b"other", &sealed).is_none());
        for at in [0, 40, sealed.len() - 1] {
            let mut changed = sealed.clone();
            *changed.get_mut(at).unwrap() ^= 1;
            assert!(open(&private, b"use", b"place", &changed).is_none(), "{at}");
        }
        assert!(open(&private, b"use", b"place", &[0; 8]).is_none());
    }
}
