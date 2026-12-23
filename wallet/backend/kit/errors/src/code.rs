// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A registered code.

use core::fmt;

/// A code of the register with its reason. Only the generated constants can build one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Code {
    number: u16,
    reason: &'static str,
}

impl Code {
    pub(crate) const fn registered(number: u16, reason: &'static str) -> Self {
        Self { number, reason }
    }

    /// The number of the code, unique over all modules.
    #[must_use]
    pub const fn number(self) -> u16 {
        self.number
    }

    /// The stable name in capitals; two modules may use the same name.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        self.reason
    }

    /// The key of the text for the person; it depends on the code alone.
    #[must_use]
    pub fn message_key(self) -> String {
        format!("error.{self}")
    }
}

impl fmt::Display for Code {
    /// Writes the form `WLT-NNNN`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WLT-{:04}", self.number)
    }
}
