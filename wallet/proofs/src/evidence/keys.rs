// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of a phone, as the enrolment of the person has them.

use alloc::vec::Vec;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};

use crate::words::{Hash, PartyId};
use crate::{Object, Refusal, Value, base64url, curve};

/// A public key on P-256 in the secure hardware of a phone.
#[derive(Clone, PartialEq, Eq)]
pub struct PersonKey {
    public: Vec<u8>,
    thumbprint: Hash,
}

impl PersonKey {
    /// Takes the uncompressed point of 65 bytes and computes the thumbprint (RFC 7638) itself.
    ///
    /// # Errors
    /// [`Refusal::Key`] if the bytes do not have this form or are no point on the curve.
    pub fn new(public: &[u8]) -> Result<Self, Refusal> {
        if !curve::is_p256_point(public) {
            return Err(Refusal::Key);
        }
        let (_, point) = public.split_at_checked(1).ok_or(Refusal::Key)?;
        let (x, y) = point.split_at_checked(32).ok_or(Refusal::Key)?;
        let mut key = Object::new();
        key.put("crv", Value::Text("P-256".into()))?;
        key.put("kty", Value::Text("EC".into()))?;
        key.put("x", Value::Text(base64url::encode(x)))?;
        key.put("y", Value::Text(base64url::encode(y)))?;
        Ok(Self {
            public: public.to_vec(),
            thumbprint: Hash::of(key.write().as_bytes()),
        })
    }

    /// The thumbprint, by which evidence and session name the key.
    #[must_use]
    pub const fn thumbprint(&self) -> Hash {
        self.thumbprint
    }

    pub(super) fn verify(&self, bytes: &[u8], signature: &[u8; 64]) -> Result<(), Refusal> {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &self.public)
            .verify(bytes, signature)
            .map_err(|_| Refusal::Signature)
    }
}

/// A person with the keys of one phone. It comes from the checking part's own register, which
/// holds only keys whose enrolment it has checked and which may be used now.
#[derive(Clone, PartialEq, Eq)]
pub struct Enrolled {
    /// The person.
    pub person: PartyId,
    /// The key that signs after the PIN; none for a person who only uses USSD.
    pub phone_key: Option<PersonKey>,
    /// The key that signs after finger or face, where the phone has one.
    pub approval_key: Option<PersonKey>,
}
