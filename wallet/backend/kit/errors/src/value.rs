// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values for the text of an error.

use kit_ids::Instant;
use kit_money::Money;

use crate::Names;

/// A value for the text of an error. It cannot carry text that was made while running, so no
/// name, number or address of a person fits into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// A count, such as the attempts left.
    Count(u32),
    /// An amount, such as the remaining limit.
    Amount(Money),
    /// A point in time.
    Instant(Instant),
    /// The name of a field of the request, fixed in the program.
    Field(&'static str),
    /// Several names of the register, such as the fields that are missing.
    Names(Names),
}
