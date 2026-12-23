// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reason for which a protected value is read.

/// One entry of the list of purposes of a module. Each module implements it for an enumeration of
/// its own; a text is refused as a purpose, so that every purpose stands in a list.
pub trait Purpose {
    /// The registered name of the purpose. It never holds anything of a person.
    fn name(&self) -> &'static str;
}
