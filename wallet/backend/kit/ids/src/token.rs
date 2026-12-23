// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Secret values that a person or a camera hands over: random tokens and payer codes.

use std::fmt;

use crate::{IdError, Random, base32, number};

const TYPED_MIN: usize = 6;
const TYPED_MAX: usize = 10;

/// 128 random bits as 26 capital characters of Crockford Base32. A credential: `Debug` shows
/// nothing, and it has neither `Display` nor an order.
#[derive(Clone)]
pub struct RandomToken(u128);

impl RandomToken {
    /// A new token.
    #[must_use]
    pub fn new(random: &dyn Random) -> Self {
        let mut bytes = [0_u8; 16];
        random.fill(&mut bytes);
        Self(u128::from_be_bytes(bytes))
    }

    /// Reads a token.
    ///
    /// # Errors
    /// `Malformed` for anything but 26 capital characters standing for 128 bits.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        base32::decode(text.as_bytes())
            .map(Self)
            .ok_or(IdError::Malformed)
    }

    /// The text of the token, for the picture of its owner and for hashing.
    #[must_use]
    pub fn reveal(&self) -> String {
        base32::encode(self.0)
    }
}

/// Compared in a time that does not depend on the place of a difference.
impl PartialEq for RandomToken {
    fn eq(&self, other: &Self) -> bool {
        std::hint::black_box(self.0 ^ other.0) == 0
    }
}

impl Eq for RandomToken {}

impl fmt::Debug for RandomToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RandomToken(..)")
    }
}

/// A payer code that is typed: 6 to 10 random digits, without a check digit. A credential:
/// `Debug` shows nothing and it cannot be compared; its owner keeps a verifier of it.
#[derive(Clone)]
pub struct PayerCode(String);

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
        Ok(Self(digits))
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
        Ok(Self(text.to_owned()))
    }

    /// The digits, for showing to the payer and for the verifier.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PayerCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PayerCode(..)")
    }
}
