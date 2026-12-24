// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Names of rules and of the values that conditions ask for.

use std::fmt;

use crate::error::PricingError;

/// The name of a rule, a movement type, a channel, a place or an account: 1 to 64 letters,
/// digits and `_ . : + -`, beginning with a letter or digit. Every other text is refused.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code(String);

impl Code {
    /// Reads a name.
    ///
    /// # Errors
    /// `Request` with the field `code` for every other form.
    pub fn parse(text: &str) -> Result<Self, PricingError> {
        let known = |byte: u8| byte.is_ascii_alphanumeric() || b"_.:+-".contains(&byte);
        let begins = text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric());
        if begins && text.len() <= 64 && text.bytes().all(known) {
            Ok(Self(text.to_owned()))
        } else {
            Err(PricingError::Request { field: "code" })
        }
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of a counter that belongs to the rule with this name.
    pub(crate) fn with_prefix(prefix: &str, code: &Self) -> Self {
        Self(format!("{prefix}:{}", code.0))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
