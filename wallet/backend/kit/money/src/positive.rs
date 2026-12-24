// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts above zero.

use std::fmt;

use crate::{Currency, Money};

/// An amount that was checked to be above zero. It is made only by [`Money::require_positive`], and
/// every function that moves money asks for it. Calculations go through [`Self::money`], because
/// their result can be zero or below. `Debug` shows the currency only.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PositiveMoney(Money);

impl PositiveMoney {
    /// Only for [`Money::require_positive`], which has checked the amount.
    pub(crate) const fn checked(amount: Money) -> Self {
        Self(amount)
    }

    /// The amount as money that can be calculated with.
    #[must_use]
    pub const fn money(self) -> Money {
        self.0
    }

    /// The currency of the amount.
    #[must_use]
    pub const fn currency(self) -> Currency {
        self.0.currency()
    }

    /// The amount as a number of smallest units. It is above zero.
    #[must_use]
    pub const fn minor_units(self) -> i64 {
        self.0.minor_units()
    }
}

impl From<PositiveMoney> for Money {
    fn from(amount: PositiveMoney) -> Self {
        amount.0
    }
}

impl fmt::Debug for PositiveMoney {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PositiveMoney({}, amount hidden)",
            self.0.currency().code()
        )
    }
}
