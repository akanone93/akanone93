// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Secret values that a person or a camera hands over: random tokens and payer codes.

use std::fmt;

use kit_class::{Purpose, Secret};

use crate::{IdError, Random, base32, number};

const TYPED_MIN: usize = 6;
const TYPED_MAX: usize = 10;

/// 128 random bits as 26 capital characters of Crockford Base32. A credential: `Debug` shows
/// nothing, it has neither `Display` nor an order, cannot be copied, is compared in constant time
/// and is overwritten when dropped.
///
/// ```compile_fail,E0599
/// // Verifies: ARC-091, SCR-161.
/// fn keep(token: &kit_ids::RandomToken) -> kit_ids::RandomToken {
///     token.clone()
/// }
/// ```
#[derive(PartialEq, Eq)]
pub struct RandomToken(Secret<String>);

impl RandomToken {
    /// A new token.
    #[must_use]
    pub fn new(random: &dyn Random) -> Self {
        let mut bytes = [0_u8; 16];
        random.fill(&mut bytes);
        Self(Secret::new(base32::encode(u128::from_be_bytes(bytes))))
    }

    /// Reads a token.
    ///
    /// # Errors
    /// `Malformed` for anything but 26 capital characters standing for 128 bits.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        base32::decode(text.as_bytes())
            .map(|_| Self(Secret::new(text.to_owned())))
            .ok_or(IdError::Malformed)
    }

    /// Gives the text of the token for the named purpose, such as the picture of its owner or the
    /// verifier. The caller must not keep a copy of it.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, purpose: &P) -> &str {
        self.0.reveal_for(purpose)
    }
}

impl fmt::Debug for RandomToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RandomToken(..)")
    }
}

/// A payer code that is typed: 6 to 10 random digits, without a check digit. A credential:
/// `Debug` shows nothing, it can be neither compared nor copied, and it is overwritten when
/// dropped; its owner keeps a verifier of it.
///
/// ```compile_fail,E0599
/// // Verifies: ARC-091, SCR-161.
/// fn keep(code: &kit_ids::PayerCode) -> kit_ids::PayerCode {
///     code.clone()
/// }
/// ```
pub struct PayerCode(Secret<String>);

impl PayerCode {
    /// A new code of `length` digits, as the setting of the institution says.
    ///
    /// # Errors
    /// `Length` outside 6 to 10.
    pub fn new(random: &dyn Random, length: usize) -> Result<Self, IdError> {
        if !(TYPED_MIN..=TYPED_MAX).contains(&length) {
            return Err(IdError::Length);
        }
        let digits = (0..length)
            .map(|_| char::from(b'0'.saturating_add(number::digit(random, 10))))
            .collect();
        Ok(Self(Secret::new(digits)))
    }

    /// Reads a typed code.
    ///
    /// # Errors
    /// `Malformed` for anything but 6 to 10 digits.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let digits = text.bytes().all(|byte| byte.is_ascii_digit());
        if !digits || !(TYPED_MIN..=TYPED_MAX).contains(&text.len()) {
            return Err(IdError::Malformed);
        }
        Ok(Self(Secret::new(text.to_owned())))
    }

    /// Gives the digits for the named purpose, such as showing them to the payer or the verifier.
    /// The caller must not keep a copy of them.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, purpose: &P) -> &str {
        self.0.reveal_for(purpose)
    }
}

impl fmt::Debug for PayerCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PayerCode(..)")
    }
}
