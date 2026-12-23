// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::format;
use alloc::string::String;

use crate::key::{Algorithm, Header};
use crate::kinds::{Common, Kind};
use crate::members::Members as _;
use crate::statement::{Statement, Unchecked};
use crate::words::{Text, Word as _};
use crate::{Object, Refusal, base64url};

/// Characters that the signature adds: a point and 64 bytes in base64url.
const SIGNATURE: usize = 87;

/// A statement without its signature. The private key stays in the key service, which gets
/// [`Draft::bytes`] and returns the signature.
#[must_use]
pub struct Draft {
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
        .put(&mut header)?;
        let mut payload = Object::new();
        common.put(&mut payload)?;
        body.put(&mut payload)?;
        let [header, payload] =
            [header, payload].map(|part| base64url::encode(part.write().as_bytes()));
        let signed = format!("{header}.{payload}");
        if signed.len().saturating_add(SIGNATURE) > T::MAX_BYTES {
            return Err(Refusal::Size);
        }
        Ok(Self { signed })
    }

    /// The bytes to be signed.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.signed.as_bytes()
    }

    /// Joins the signature: 64 bytes, for ES256 the two numbers one after the other. The result
    /// is unchecked like any other, because this library has not seen the key.
    pub fn sign(self, signature: &[u8; 64]) -> Statement<Unchecked> {
        Statement::received(format!("{}.{}", self.signed, base64url::encode(signature)))
    }
}
