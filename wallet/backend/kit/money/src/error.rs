// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The refusals of this crate.

use std::error::Error;
use std::fmt;

/// Why a value or a calculation was refused. It never holds the value itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyError {
    /// The code is not in the register of currencies.
    UnknownCurrency,
    /// The text is not a decimal number in the one accepted form.
    MalformedText,
    /// The text has more decimals than the currency or the rate allows.
    TooManyDecimals,
    /// The number in the text is larger than the type can hold.
    OutOfRange,
    /// The value has to be above zero.
    NotPositive,
    /// A percentage was below zero.
    NegativePercentage,
    /// A split has no receiver with a share above zero.
    NoReceivers,
    /// The percentages of a split do not add up to 100%.
    SharesNotWhole,
    /// A rate was used at a moment when it no longer counts.
    RateExpired,
    /// Two currencies met in one calculation or comparison.
    CurrencyMismatch,
    /// The result of a calculation is larger than the type can hold.
    Overflow,
}

impl MoneyError {
    /// The registered code of this refusal. A value from outside gives `WLT-0002`; a calculation
    /// that the program should never have started gives `WLT-0001`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownCurrency
            | Self::MalformedText
            | Self::TooManyDecimals
            | Self::OutOfRange
            | Self::NotPositive
            | Self::NegativePercentage
            | Self::NoReceivers
            | Self::SharesNotWhole
            | Self::RateExpired => "WLT-0002",
            Self::CurrencyMismatch | Self::Overflow => "WLT-0001",
        }
    }
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownCurrency => "the currency is not registered",
            Self::MalformedText => "the text is not a decimal number",
            Self::TooManyDecimals => "the text has too many decimals",
            Self::OutOfRange => "the number is out of range",
            Self::NotPositive => "the value is not above zero",
            Self::NegativePercentage => "the percentage is below zero",
            Self::NoReceivers => "the split has no receiver",
            Self::SharesNotWhole => "the shares do not add up to the whole",
            Self::RateExpired => "the rate is no longer valid",
            Self::CurrencyMismatch => "the currencies differ",
            Self::Overflow => "the result is out of range",
        })
    }
}

impl Error for MoneyError {}
