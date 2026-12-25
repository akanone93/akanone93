// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The exporter of HPKE (RFC 9180 §5.3), which the HPKE of `rustls` does not give. Calls are
//! opened with `rustls`; only the key of the answer is derived here, with HMAC, HKDF and ECDH of
//! `aws-lc-rs`. The suite is DHKEM(P-256, HKDF-SHA256) with HKDF-SHA256.

use aws_lc_rs::agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree};
use aws_lc_rs::{hkdf, hmac};
use zeroize::Zeroizing;

/// The AEAD of the sealed call: AES-256-GCM.
pub const AES_256: u16 = 2;
/// The length of the base nonce.
const NONCE: usize = 12;

/// A secret of 32 bytes that is cleared when dropped.
pub type Secret = Zeroizing<[u8; 32]>;

struct Length(usize);

impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

/// The name of the key agreement (0x0010) or of the whole suite, with this AEAD.
#[derive(Clone, Copy)]
enum Id {
    Kem,
    Suite(u16),
}

impl Id {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Kem => b"KEM\x00\x10".to_vec(),
            Self::Suite(aead) => [&b"HPKE\x00\x10\x00\x01"[..], &aead.to_be_bytes()].concat(),
        }
    }

    fn extract(self, salt: &[u8], label: &str, secret: &[u8]) -> Secret {
        let labelled =
            Zeroizing::new([b"HPKE-v1", &self.bytes()[..], label.as_bytes(), secret].concat());
        let tag = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, salt), &labelled);
        let mut out = Zeroizing::new([0; 32]);
        for (to, from) in out.iter_mut().zip(tag.as_ref()) {
            *to = *from;
        }
        out
    }

    fn expand(self, secret: &Secret, label: &str, info: &[u8], out: &mut [u8]) -> Option<()> {
        let length = u16::try_from(out.len()).ok()?.to_be_bytes();
        let suite = self.bytes();
        let parts: [&[u8]; 5] = [&length, b"HPKE-v1", &suite, label.as_bytes(), info];
        hkdf::Prk::new_less_safe(hkdf::HKDF_SHA256, secret.as_slice())
            .expand(&parts, Length(out.len()))
            .ok()?
            .fill(out)
            .ok()
    }
}

/// The shared secret of the key agreement, from the result of ECDH, the encapsulated key and
/// the public key of the receiver (RFC 9180 §4.1).
#[must_use]
pub fn kem_secret(dh: &[u8], enc: &[u8], receiver: &[u8]) -> Option<Secret> {
    let prk = Id::Kem.extract(&[], "eae_prk", dh);
    let mut out = Zeroizing::new([0; 32]);
    let context = [enc, receiver].concat();
    Id::Kem.expand(&prk, "shared_secret", &context, out.as_mut_slice())?;
    Some(out)
}

/// The shared secret as the receiver computes it.
#[must_use]
pub fn received(private: &[u8], enc: &[u8]) -> Option<Secret> {
    let private = PrivateKey::from_private_key(&ECDH_P256, private).ok()?;
    let public = private.compute_public_key().ok()?;
    let other = UnparsedPublicKey::new(&ECDH_P256, enc);
    agree(&private, other, (), |dh| {
        kem_secret(dh, enc, public.as_ref()).ok_or(())
    })
    .ok()
}

/// What the key schedule of the base mode gives.
pub struct Schedule {
    /// The key of the AEAD.
    pub key: Zeroizing<Vec<u8>>,
    /// Its first nonce.
    pub nonce: [u8; NONCE],
    aead: u16,
    exporter: Secret,
}

impl Schedule {
    /// The schedule of RFC 9180 §5.1 in base mode, for an AEAD with a key of `size` bytes.
    #[must_use]
    pub fn new(shared: &Secret, info: &[u8], aead: u16, size: usize) -> Option<Self> {
        let id = Id::Suite(aead);
        let psk = id.extract(&[], "psk_id_hash", &[]);
        let hashed = id.extract(&[], "info_hash", info);
        let context = [&[0][..], psk.as_slice(), hashed.as_slice()].concat();
        let secret = id.extract(shared.as_slice(), "secret", &[]);
        let mut key = Zeroizing::new(vec![0; size]);
        let mut nonce = [0; NONCE];
        let mut exporter = Zeroizing::new([0; 32]);
        id.expand(&secret, "key", &context, &mut key)?;
        id.expand(&secret, "base_nonce", &context, &mut nonce)?;
        id.expand(&secret, "exp", &context, exporter.as_mut_slice())?;
        Some(Self {
            key,
            nonce,
            aead,
            exporter,
        })
    }

    /// The exporter of RFC 9180 §5.3.
    #[must_use]
    pub fn export(&self, context: &[u8], out: &mut [u8]) -> Option<()> {
        Id::Suite(self.aead).expand(&self.exporter, "sec", context, out)
    }
}
