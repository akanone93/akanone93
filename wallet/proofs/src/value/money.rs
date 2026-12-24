// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts, exchange rates and percentages as a person reads them.

use alloc::borrow::ToOwned as _;
use alloc::format;
use alloc::string::{String, ToString as _};

use crate::Refusal;
use crate::words::{Amount, Currency, Word};

/// The currencies of ISO 4217 that people pay with, by the number of their decimals. A code that
/// stands in no list is refused.
const CURRENCIES: &[(usize, &str)] = &[
    (
        0,
        "BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX VND VUV XAF XOF XPF",
    ),
    (
        2,
        "AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BMD BND BOB BRL BSD BTN BWP BYN BZD CAD \
         CDF CHF CNY COP CRC CUP CVE CZK DKK DOP DZD EGP ERN ETB EUR FJD FKP GBP GEL GHS GIP GMD \
         GTQ GYD HKD HNL HTG HUF IDR ILS INR IRR JMD KES KGS KHR KPW KYD KZT LAK LBP LKR LRD LSL \
         MAD MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD PAB PEN \
         PGK PHP PKR PLN QAR RON RSD RUB SAR SBD SCR SDG SEK SGD SHP SLE SOS SRD SSP STN SVC SYP \
         SZL THB TJS TMT TOP TRY TTD TWD TZS UAH USD UYU UZS VED VES WST XCD XCG YER ZAR ZMW ZWG",
    ),
    (3, "BHD IQD JOD KWD LYD OMR TND"),
];

/// Loyalty points are counted whole, in private codes of `XP` and one letter. The two codes of
/// this form that ISO 4217 has given to metals are neither points nor money that people pay with.
fn is_points(code: &str) -> bool {
    code.starts_with("XP") && !matches!(code, "XPD" | "XPT")
}

fn decimals(currency: &Currency) -> Option<usize> {
    let code = currency.write();
    CURRENCIES
        .iter()
        .find(|(_, codes)| codes.split(' ').any(|known| known == code))
        .map(|(decimals, _)| *decimals)
        .or_else(|| is_points(&code).then_some(0))
}

/// Money as a person reads it, `1250000.00 ETB`: smallest units and a currency whose decimals the
/// library knows, or points, which have none. It may be zero, for example where there are no
/// charges.
#[derive(Clone, PartialEq, Eq)]
pub struct Money {
    minor_units: u64,
    currency: Currency,
}

impl Money {
    /// Refuses a currency that the library does not know, and a number that does not fit into a
    /// signed 64-bit integer.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(minor_units: u64, currency: Currency) -> Result<Self, Refusal> {
        if decimals(&currency).is_none() || i64::try_from(minor_units).is_err() {
            return Err(Refusal::Content);
        }
        Ok(Self {
            minor_units,
            currency,
        })
    }

    /// An amount of a statement with its currency.
    ///
    /// # Errors
    /// [`Refusal::Content`] if the library does not know the currency.
    pub fn of(amount: Amount, currency: &Currency) -> Result<Self, Refusal> {
        Self::new(amount.minor_units(), currency.clone())
    }

    /// The number of smallest units.
    #[must_use]
    pub const fn minor_units(&self) -> u64 {
        self.minor_units
    }

    /// The currency.
    #[must_use]
    pub const fn currency(&self) -> &Currency {
        &self.currency
    }

    /// Refuses another currency and a sum that is too large.
    pub(crate) fn plus(&self, other: &Self) -> Result<Self, Refusal> {
        if self.currency != other.currency {
            return Err(Refusal::Content);
        }
        let sum = self.minor_units.checked_add(other.minor_units);
        Self::new(sum.ok_or(Refusal::Content)?, self.currency.clone())
    }

    /// Refuses zero.
    pub(crate) fn above_zero(&self) -> Result<Self, Refusal> {
        if self.minor_units == 0 {
            Err(Refusal::Content)
        } else {
            Ok(self.clone())
        }
    }
}

impl Word for Money {
    fn guess(text: &str) -> Option<Self> {
        let (number, currency) = text.split_once(' ')?;
        let digits: String = number.chars().filter(|letter| *letter != '.').collect();
        Self::new(digits.parse().ok()?, Currency::guess(currency)?).ok()
    }

    fn write(&self) -> String {
        let places = decimals(&self.currency).unwrap_or(0);
        let digits = format!("{:0>1$}", self.minor_units, places.saturating_add(1));
        let whole = digits.len().saturating_sub(places);
        let (whole, part) = digits.split_at_checked(whole).unwrap_or((&digits, ""));
        let point = if part.is_empty() { "" } else { "." };
        format!("{whole}{point}{part} {}", self.currency.write())
    }
}

/// An exchange rate, `1 USD = 57.25 ETB`: at most 12 decimals, no zero at the end, above zero.
#[derive(Clone, PartialEq, Eq)]
pub struct Rate {
    base: Currency,
    quote: Currency,
    value: String,
}

impl Rate {
    /// One unit of `base` costs `value` units of `quote`. Refuses a value in another form and a
    /// rate between a currency and itself.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(base: Currency, quote: Currency, value: &str) -> Result<Self, Refusal> {
        let known = decimals(&base).is_some() && decimals(&quote).is_some() && base != quote;
        if known && is_decimal(value, 12) && value != "0" {
            Ok(Self {
                base,
                quote,
                value: value.to_owned(),
            })
        } else {
            Err(Refusal::Content)
        }
    }

    /// Whether it is a rate between these two currencies, in one direction or the other.
    pub(crate) fn joins(&self, one: &Currency, other: &Currency) -> bool {
        let (base, quote) = (&self.base, &self.quote);
        (base == one && quote == other) || (base == other && quote == one)
    }
}

impl Word for Rate {
    fn guess(text: &str) -> Option<Self> {
        let (base, quote) = text.strip_prefix("1 ")?.split_once(" = ")?;
        let (value, quote) = quote.split_once(' ')?;
        Self::new(Currency::guess(base)?, Currency::guess(quote)?, value).ok()
    }

    fn write(&self) -> String {
        let (base, quote) = (self.base.write(), self.quote.write());
        format!("1 {base} = {} {quote}", self.value)
    }
}

/// Digits with at most `most` decimals: no zero in front or at the end, no point without decimals,
/// at most 18 digits before it.
fn is_decimal(text: &str, most: usize) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit());
    let (whole, part) = text
        .split_once('.')
        .map_or((text, None), |(whole, part)| (whole, Some(part)));
    digits(whole)
        && whole.len() <= 18
        && (whole == "0" || !whole.starts_with('0'))
        && part.is_none_or(|part| digits(part) && part.len() <= most && !part.ends_with('0'))
}

/// A percentage in parts per million, written in percent: `1.5`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Percent(u32);

impl Percent {
    /// So many parts per million: 1.5% is 15000.
    #[must_use]
    pub const fn from_ppm(ppm: u32) -> Self {
        Self(ppm)
    }
}

impl Word for Percent {
    fn guess(text: &str) -> Option<Self> {
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        format!("{whole}{part:0<4}").parse().ok().map(Self)
    }

    fn write(&self) -> String {
        let (whole, part) = (self.0 / 10_000, self.0 % 10_000);
        if part == 0 {
            return whole.to_string();
        }
        let part = format!("{part:04}");
        format!("{whole}.{}", part.trim_end_matches('0'))
    }
}
