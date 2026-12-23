// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::vec::Vec;

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED, ED25519, UnparsedPublicKey, VerificationAlgorithm,
};

use crate::kinds::Kind;
use crate::words::{CellId, Text};
use crate::{Object, Refusal};

codes! {
    /// The methods of signature. The method belongs to the registered key; a statement that names
    /// another one is refused. A further method is a further line here.
    pub enum Algorithm {
        /// ECDSA on P-256 with SHA-256.
        Es256 = "ES256",
        /// Ed25519.
        EdDsa = "EdDSA",
    }
}

members! {
    /// The header of a statement: these three members and nothing else.
    pub(crate) struct Header {
        /// Method.
        "alg" alg: Algorithm,
        /// Name of the key.
        "kid" kid: Text,
        /// Type of the statement.
        "typ" typ: Text,
    }
}

impl Header {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        use crate::members::Members as _;
        let mut members = Object::read(bytes, bytes.len())?;
        let header = Self::take(&mut members)?;
        members.finish()?;
        Ok(header)
    }
}

/// A public key that signs statements of one type, for one part of one cell.
#[derive(Clone)]
pub struct Key {
    kid: Text,
    alg: Algorithm,
    typ: &'static str,
    iss: Text,
    cell: CellId,
    public: Vec<u8>,
}

impl Key {
    /// Registers a key for the type `T`. `public` is the uncompressed point of 65 bytes for
    /// ES256 and the 32 bytes of the key for Ed25519; every other form is refused.
    ///
    /// # Errors
    /// [`Refusal::Key`] if the bytes do not have the form of the method.
    pub fn new<T: Kind>(
        kid: Text,
        alg: Algorithm,
        iss: Text,
        cell: CellId,
        public: &[u8],
    ) -> Result<Self, Refusal> {
        let fits = match alg {
            Algorithm::Es256 => public.len() == 65 && public.first() == Some(&4),
            Algorithm::EdDsa => public.len() == 32,
        };
        if !fits {
            return Err(Refusal::Key);
        }
        Ok(Self {
            kid,
            alg,
            typ: T::TYP,
            iss,
            cell,
            public: public.to_vec(),
        })
    }

    /// Name of the key.
    #[must_use]
    pub const fn kid(&self) -> &Text {
        &self.kid
    }

    pub(crate) const fn cell(&self) -> &CellId {
        &self.cell
    }

    pub(crate) fn verify(&self, content: &[u8], signature: &[u8]) -> Result<(), Refusal> {
        let method: &'static dyn VerificationAlgorithm = match self.alg {
            Algorithm::Es256 => &ECDSA_P256_SHA256_FIXED,
            Algorithm::EdDsa => &ED25519,
        };
        UnparsedPublicKey::new(method, &self.public)
            .verify(content, signature)
            .map_err(|_| Refusal::Signature)
    }
}

/// The keys that a receiver knows. It holds only keys that may be used now: the receiver takes an
/// ended key out.
#[derive(Clone, Default)]
pub struct Keys(Vec<Key>);

impl Keys {
    /// Refuses two entries with one name, and one key under two names: a key signs one type for
    /// one cell.
    ///
    /// # Errors
    /// [`Refusal::Key`].
    pub fn new(keys: Vec<Key>) -> Result<Self, Refusal> {
        let mut known = Self::default();
        for key in keys {
            if known
                .0
                .iter()
                .any(|other| other.kid == key.kid || other.public == key.public)
            {
                return Err(Refusal::Key);
            }
            known.0.push(key);
        }
        Ok(known)
    }

    /// The key that the header names, if it is registered for this type, method and part.
    pub(crate) fn find<T: Kind>(&self, header: &Header, iss: &Text) -> Result<&Key, Refusal> {
        self.0
            .iter()
            .find(|key| key.kid == header.kid)
            .filter(|key| key.typ == T::TYP && key.alg == header.alg && key.iss == *iss)
            .ok_or(Refusal::Key)
    }
}
