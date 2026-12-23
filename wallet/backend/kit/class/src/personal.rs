// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of the class personal.

use crate::Purpose;

/// A name, number, address or text of a person. It refuses to become text for a log, event, record
/// or error, and leaves the wrapper only through [`Self::reveal_for`].
#[derive(Clone, PartialEq, Eq)]
pub struct Personal<T> {
    value: T,
}

impl<T> Personal<T> {
    /// Protects a value.
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self { value }
    }

    /// Gives the bare value for the named purpose. The caller answers for it from here on.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, _purpose: &P) -> &T {
        &self.value
    }
}
