// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exchange: one mid rate for both directions, a margin, and an amount that is never rounded in
//! favour of the customer, so that changing money forth and back gives no gain.

use kit_ids::Instant;
use kit_money::{Currency, Money, MoneyError, PositiveMoney, Ppm, Rate};

use crate::Code;
use crate::choose::{Market, Need, Rule, arrange, markets, pick};
use crate::condition::Condition;
use crate::error::{PricingFault, PricingRefusal};
use crate::facts::{Facts, NumberField};
use crate::finding::Finding;
use crate::region::Allowed;

const ONE: i128 = 1_000_000_000_000;
const WHOLE: i128 = 1_000_000;

/// The mid rate of a pair: one unit of `base` is worth this many units of `quote`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidRate {
    base: Currency,
    quote: Currency,
    scaled: i128,
}

/// The decimals of a number of 12 decimals, in the shortest form.
fn decimal_text(scaled: i128) -> String {
    let whole = scaled.checked_div(ONE).unwrap_or(0);
    let rest = scaled.checked_rem(ONE).unwrap_or(0);
    let text = format!("{whole}.{rest:012}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl MidRate {
    /// Reads a rate from its decimal text with at most 12 decimals.
    ///
    /// # Errors
    /// `Money` for the same currency twice, for zero and below, and for every other text.
    pub fn parse(base: Currency, quote: Currency, text: &str) -> Result<Self, PricingFault> {
        let end = Instant::from_unix_millis(0).map_err(|_| MoneyError::OutOfRange)?;
        let text = Rate::parse(base, quote, text, end)?.value_text();
        let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
        let digits = format!("{whole}{decimals:0<12}");
        let scaled = digits.parse().map_err(|_| MoneyError::OutOfRange)?;
        Ok(Self {
            base,
            quote,
            scaled,
        })
    }

    /// The currency of which one unit is priced.
    #[must_use]
    pub const fn base(self) -> Currency {
        self.base
    }

    /// The currency of the price.
    #[must_use]
    pub const fn quote(self) -> Currency {
        self.quote
    }

    /// The value as decimal text in its shortest form.
    #[must_use]
    pub fn value_text(self) -> String {
        decimal_text(self.scaled)
    }

    /// The value of one unit of `from` in the other currency, as a fraction of whole numbers.
    fn fraction(self, from: Currency) -> Result<(i128, i128), PricingFault> {
        if from == self.base {
            Ok((self.scaled, ONE))
        } else if from == self.quote {
            Ok((ONE, self.scaled))
        } else {
            Err(MoneyError::CurrencyMismatch.into())
        }
    }

    fn other(self, currency: Currency) -> Currency {
        if currency == self.base {
            self.quote
        } else {
            self.base
        }
    }

    /// The value of an amount at the mid rate, rounded half to even once. For comparisons, for
    /// example with a limit in another currency; never for money that is paid out.
    ///
    /// # Errors
    /// `Money` if the amount has neither currency or the result is too large.
    pub fn value_of(self, amount: Money) -> Result<Money, PricingFault> {
        let to = self.other(amount.currency());
        let (dividend, divisor) = in_units(amount, to, self.fraction(amount.currency())?)?;
        let divisor = u128::try_from(divisor)
            .ok()
            .and_then(std::num::NonZeroU128::new);
        let divisor = divisor.ok_or(MoneyError::Overflow)?;
        Ok(Money::from_fraction(to, dividend, divisor)?)
    }
}

/// The amount times the fraction, in the smallest unit of the other currency.
fn in_units(
    amount: Money,
    to: Currency,
    (up, down): (i128, i128),
) -> Result<(i128, i128), MoneyError> {
    let (own, other) = (amount.currency().decimals(), to.decimals());
    let more = 10_i128.checked_pow(u32::from(other.saturating_sub(own)));
    let fewer = 10_i128.checked_pow(u32::from(own.saturating_sub(other)));
    let dividend = i128::from(amount.minor_units())
        .checked_mul(up)
        .and_then(|product| product.checked_mul(more?));
    let divisor = fewer.and_then(|fewer| fewer.checked_mul(down));
    dividend.zip(divisor).ok_or(MoneyError::Overflow)
}

fn rounded_down(to: Currency, (dividend, divisor): (i128, i128)) -> Result<Money, MoneyError> {
    let units = dividend
        .checked_div_euclid(divisor)
        .ok_or(MoneyError::Overflow)?;
    i64::try_from(units)
        .map(|units| Money::new(to, units))
        .map_err(|_| MoneyError::Overflow)
}

/// The rate of a quote with everything that a customer must see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeQuote {
    /// The rate for the customer, from the currency that is given to the one that is received.
    /// It stays fixed until its end.
    pub rate: Rate,
    /// What the institution keeps, in the currency that is received.
    pub margin: Money,
    /// What the customer receives.
    pub received: Money,
}

/// Calculates what a customer receives for an amount. The rate for the customer and the amount
/// are rounded down: rounding half to even could give a gain when money is changed forth and
/// back.
///
/// # Errors
/// `RateNotAvailable` if nothing would be received; `Money` if the amount has neither currency.
pub fn exchange(
    mid: MidRate,
    margin: Ppm,
    amount: PositiveMoney,
    valid_until: Instant,
) -> Result<ExchangeQuote, PricingFault> {
    let from = amount.currency();
    let to = mid.other(from);
    let (up, down) = mid.fraction(from)?;
    let none = || PricingFault::from(PricingRefusal::RateNotAvailable);
    let kept = WHOLE
        .checked_sub(i128::from(margin.parts()))
        .filter(|kept| *kept > 0);
    let scaled = kept
        .and_then(|kept| up.checked_mul(kept))
        .and_then(|value| value.checked_mul(ONE))
        .zip(down.checked_mul(WHOLE))
        .and_then(|(value, divisor)| value.checked_div_euclid(divisor))
        .filter(|scaled| *scaled > 0)
        .ok_or_else(none)?;
    let at_mid = rounded_down(to, in_units(amount.money(), to, (up, down))?)?;
    let received = rounded_down(to, in_units(amount.money(), to, (scaled, ONE))?)?;
    if received.minor_units() <= 0 {
        return Err(none());
    }
    Ok(ExchangeQuote {
        rate: Rate::parse(from, to, &decimal_text(scaled), valid_until)?,
        margin: at_mid.checked_sub(received)?,
        received,
    })
}

/// The margin of one direction of a pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarginRule {
    /// The name.
    pub code: Code,
    /// The currency that the customer gives.
    pub from: Currency,
    /// The currency that the customer receives.
    pub to: Currency,
    /// When it applies: segment, amount and other facts.
    pub when: Condition,
    /// The margin.
    pub margin: Ppm,
}

impl Rule for MarginRule {
    fn code(&self) -> &Code {
        &self.code
    }

    fn when(&self) -> &Condition {
        &self.when
    }

    fn market(&self) -> Market {
        (self.from, Some(self.to))
    }
}

/// The margins as they come from the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarginSet {
    /// The name.
    pub code: Code,
    /// The version.
    pub version: u32,
    /// The start.
    pub effective_from: Instant,
    /// The rules.
    pub rules: Vec<MarginRule>,
}

/// Margins that have passed their check.
#[derive(Debug, Clone)]
pub struct CheckedMargins {
    pub(crate) set: MarginSet,
    pub(crate) order: Vec<usize>,
}

impl CheckedMargins {
    /// Checks the margins: exactly one for every allowed exchange, each below 100%.
    ///
    /// # Errors
    /// `WLT-1210` with an example.
    pub fn check(set: MarginSet, allowed: &[Allowed]) -> Result<Self, PricingFault> {
        if let Some(rule) = set.rules.iter().find(|rule| rule.margin >= Ppm::WHOLE) {
            return Err(Finding::Value(rule.code.clone()).into());
        }
        let exchanges = allowed.iter().filter_map(|allowed| {
            let to = allowed
                .received_currency
                .filter(|to| *to != allowed.currency)?;
            Some(((allowed.currency, Some(to)), allowed))
        });
        let arranged = arrange(&set.rules, markets(exchanges), Need::One)?;
        Ok(Self {
            set,
            order: arranged.order,
        })
    }

    /// The margins.
    #[must_use]
    pub const fn set(&self) -> &MarginSet {
        &self.set
    }

    /// The margin for an amount that is changed into another currency.
    ///
    /// # Errors
    /// `RateNotAvailable` if no rule applies; `Request` if a fact is missing.
    pub fn margin(
        &self,
        amount: PositiveMoney,
        to: Currency,
        facts: &Facts,
    ) -> Result<Ppm, PricingFault> {
        let facts = facts
            .clone()
            .with_number(NumberField::Amount, amount.minor_units());
        let market = (amount.currency(), Some(to));
        pick(&self.set.rules, &self.order, market, &facts)?
            .map(|rule| rule.margin)
            .ok_or_else(|| PricingRefusal::RateNotAvailable.into())
    }
}
