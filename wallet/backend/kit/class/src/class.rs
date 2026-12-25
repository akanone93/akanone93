// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The classes of data (security §6.1), as a property of a type.

use zeroize::Zeroize;

use crate::{FreeText, Personal, Secret, Sensitive};

/// The class of a value. A later class is stricter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// Fees, rates, places, help, terms.
    Public,
    /// IDs, codes, amounts, states, settings.
    Internal,
    /// Name, number, address, account number, free text of a person.
    Personal,
    /// Identity numbers, pictures, biometric results, income, screening results.
    Sensitive,
    /// PIN, keys, tokens, one-time codes, credentials.
    Secret,
}

/// A type whose values have one class.
pub trait Classed {
    /// The class of every value of the type.
    const CLASS: Class;
}

impl<T> Classed for Personal<T> {
    const CLASS: Class = Class::Personal;
}

impl<T> Classed for Sensitive<T> {
    const CLASS: Class = Class::Sensitive;
}

impl<T: Zeroize> Classed for Secret<T> {
    const CLASS: Class = Class::Secret;
}

impl Classed for FreeText {
    const CLASS: Class = Class::Personal;
}
