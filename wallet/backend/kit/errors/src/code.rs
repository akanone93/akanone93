// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Registered codes. Only the generated constants and functions can build one.

use core::fmt;

use crate::Value;

/// A code of the register with its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Code {
    number: u16,
    reason: &'static str,
    alarm: bool,
}

impl Code {
    pub(crate) const fn registered(number: u16, reason: &'static str) -> Self {
        Self {
            number,
            reason,
            alarm: false,
        }
    }

    /// A code whose table says that it only raises an alarm.
    pub(crate) const fn alarm(number: u16, reason: &'static str) -> Self {
        Self {
            number,
            reason,
            alarm: true,
        }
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

    /// Whether the code only raises an alarm. A [`crate::Failure`] never shows such a code.
    #[must_use]
    pub const fn is_alarm(self) -> bool {
        self.alarm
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

/// The most values that one code can have.
const MAX_VALUES: usize = 3;

type Slots = [Option<(&'static str, Value)>; MAX_VALUES];

/// A registered code with the values that the register lists for it. The generated functions
/// take each value with its type, so no code can carry a value that is not listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registered {
    code: Code,
    values: Slots,
}

impl Registered {
    pub(crate) const fn plain(code: Code) -> Self {
        Self::with(code, [None; MAX_VALUES])
    }

    pub(crate) const fn with(code: Code, values: Slots) -> Self {
        Self { code, values }
    }

    /// The code without its values.
    #[must_use]
    pub const fn code(self) -> Code {
        self.code
    }

    /// The named values for the text.
    #[must_use]
    pub fn values(self) -> Vec<(&'static str, Value)> {
        self.values.into_iter().flatten().collect()
    }
}

/// One of the few codes under which an unknown outcome leaves a program. It fits only into
/// [`crate::Unresolved`], never into the statement of a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnknownCode(Code);

impl UnknownCode {
    /// The time ran out after money may have moved.
    pub const DEADLINE_EXCEEDED: Self =
        Self(crate::codes::general::General::DEADLINE_EXCEEDED.code());

    pub(crate) const fn registered(code: Code) -> Self {
        Self(code)
    }

    /// The registered code.
    #[must_use]
    pub const fn code(self) -> Code {
        self.0
    }
}
