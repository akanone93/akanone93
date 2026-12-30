// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::borrow::ToOwned as _;
use alloc::format;
use alloc::string::String;

use crate::key::{Algorithm, Header};
use crate::kinds::{Common, Kind};
use crate::members::{INSIDE, Members as _};
use crate::statement::{Statement, Unchecked};
use crate::words::{Text, Word as _};
use crate::{Object, Refusal, base64url, curve};

/// A statement without its signature. The private key stays in the key service, which gets
/// [`Draft::bytes`] and returns the signature.
#[must_use]
pub struct Draft {
    alg: Algorithm,
    signed: String,
}

impl Draft {
    /// Writes header and payload. Refuses what every receiver would refuse: too long, a wrong
    /// length of life, a wrong form of `jti`, or members that do not fit each other.
    ///
    /// # Errors
    /// [`Refusal::Size`], [`Refusal::Time`] or [`Refusal::Content`].
    pub fn new<T: Kind>(
        alg: Algorithm,
        kid: &Text,
        common: &Common,
        body: &T,
    ) -> Result<Self, Refusal> {
        common.agrees_with(body)?;
        let mut header = Object::new();
        Header {
            alg,
            kid: kid.clone(),
            typ: Text::read(T::TYP)?,
        }
        .put(&mut header, INSIDE)?;
        let mut payload = Object::new();
        common.put(&mut payload, INSIDE)?;
        body.put(&mut payload, INSIDE)?;
        let [header, payload] =
            [header, payload].map(|part| base64url::encode(part.write().as_bytes()));
        let signed = format!("{header}.{payload}");
        // A point and the signature, four letters for each three bytes.
        let signature = alg.signature_bytes().saturating_mul(4).div_ceil(3);
        if signed.len().saturating_add(signature) >= T::MAX_BYTES {
            return Err(Refusal::Size);
        }
        Ok(Self { alg, signed })
    }

    /// The bytes to be signed.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.signed.as_bytes()
    }

    /// Joins the signature of the key service, for ES256 the two numbers one after the other. A
    /// high `s` is turned into the low one, the only form that a receiver takes. The result is
    /// unchecked like any other, because this library has not seen the key.
    ///
    /// # Errors
    /// [`Refusal::Signature`] if it has another length than [`Algorithm::signature_bytes`].
    pub fn sign(self, signature: &[u8]) -> Result<Statement<Unchecked>, Refusal> {
        if signature.len() != self.alg.signature_bytes() {
            return Err(Refusal::Signature);
        }
        let mut signature = signature.to_owned();
        if self.alg == Algorithm::Es256 {
            curve::lower_s(&mut signature);
        }
        let signature = base64url::encode(&signature);
        Ok(Statement::received(format!("{}.{signature}", self.signed)))
    }
}
