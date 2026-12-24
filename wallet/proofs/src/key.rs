// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::format;
use alloc::vec::Vec;

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED, ED25519, UnparsedPublicKey, VerificationAlgorithm,
};

use crate::curve;
use crate::kinds::{Env, Kind};
use crate::words::{CellId, Text, Word as _};
use crate::{Object, Refusal};

codes! {
    /// The methods of signature. The method belongs to the registered key; a statement that names
    /// another one is refused. What a method needs stands in the three functions below, so a
    /// further one changes nothing for the makers of statements.
    pub enum Algorithm {
        /// ECDSA on P-256 with SHA-256, only with the low `s`.
        Es256 = "ES256",
        /// Ed25519.
        EdDsa = "EdDSA",
    }
}

impl Algorithm {
    /// The length of a signature in bytes. For ES256 it is the two numbers one after the other.
    #[must_use]
    pub const fn signature_bytes(self) -> usize {
        match self {
            Self::Es256 | Self::EdDsa => 64,
        }
    }

    /// Whether a public key has the one form of this method and is a genuine point of its curve,
    /// not of small order.
    fn takes(self, public: &[u8]) -> bool {
        match self {
            Self::Es256 => curve::is_p256_point(public),
            Self::EdDsa => curve::is_ed25519_key(public),
        }
    }

    fn verify(self, public: &[u8], content: &[u8], signature: &[u8]) -> Result<(), Refusal> {
        let (method, one_text): (&'static dyn VerificationAlgorithm, bool) = match self {
            Self::Es256 => (&ECDSA_P256_SHA256_FIXED, curve::has_low_s(signature)),
            Self::EdDsa => (&ED25519, true),
        };
        if !one_text {
            return Err(Refusal::Signature);
        }
        UnparsedPublicKey::new(method, public)
            .verify(content, signature)
            .map_err(|_| Refusal::Signature)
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
        use crate::members::{INSIDE, Members as _};
        let mut members = Object::read(bytes, bytes.len())?;
        let header = Self::take(&mut members, INSIDE)?;
        members.finish()?;
        Ok(header)
    }
}

/// A public key that signs statements of one type, for one part of one cell and environment.
#[derive(Clone)]
pub struct Key {
    kid: Text,
    alg: Algorithm,
    typ: &'static str,
    iss: Text,
    cell: CellId,
    env: Env,
    public: Vec<u8>,
}

impl Key {
    /// Registers a key for the type `T`. `public` is the uncompressed point of 65 bytes for
    /// ES256 and the 32 bytes of the key for Ed25519. Refuses every other form, a point that is
    /// not on the curve or of small order, and an issuer that names another cell or environment.
    ///
    /// # Errors
    /// [`Refusal::Key`] for the bytes, [`Refusal::Issuer`] for the issuer.
    pub fn new<T: Kind>(
        kid: Text,
        alg: Algorithm,
        iss: Text,
        cell: CellId,
        env: Env,
        public: &[u8],
    ) -> Result<Self, Refusal> {
        if !alg.takes(public) {
            return Err(Refusal::Key);
        }
        if !is_at_home(iss.as_str(), &cell, env) {
            return Err(Refusal::Issuer);
        }
        Ok(Self {
            kid,
            alg,
            typ: T::TYP,
            iss,
            cell,
            env,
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

    pub(crate) const fn env(&self) -> Env {
        self.env
    }

    /// Whether it is the same key, whatever the names are.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.public == other.public
    }

    pub(crate) fn verify(&self, content: &[u8], signature: &[u8]) -> Result<(), Refusal> {
        self.alg.verify(&self.public, content, signature)
    }
}

/// Whether an identity of the form `spiffe://<cell>.<environment>/<part>` belongs to this cell and
/// environment. An issuer without this form is no part, for example the technical user of a
/// company, and names neither.
fn is_at_home(iss: &str, cell: &CellId, env: Env) -> bool {
    let home = format!("{}.{}/", cell.write(), env.write());
    iss.strip_prefix("spiffe://")
        .is_none_or(|rest| rest.starts_with(&home))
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
                .any(|other| other.kid == key.kid || other.is_same(&key))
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
