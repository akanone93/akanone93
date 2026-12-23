// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is wrong with a set of rules, with an example that staff can check by hand.

use std::fmt;

use kit_money::{Currency, Money, MoneyError};

use crate::error::{PricingError, PricingRefusal};
use crate::facts::{CodeField, Facts, NumberField};
use crate::{Code, region::Region};

/// A case in which a set of rules is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// The amount of the movement.
    pub amount: Money,
    /// The other facts that matter. A field that is not named can have any other value.
    pub facts: Facts,
}

impl Example {
    pub(crate) fn of(region: &Region, currency: Currency) -> Self {
        Self::at(region, currency, region.middle(NumberField::Amount))
    }

    pub(crate) fn at(region: &Region, currency: Currency, amount: i64) -> Self {
        Self {
            amount: Money::new(currency, amount),
            facts: region.sample(),
        }
    }
}

impl fmt::Display for Example {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let amount = self.amount;
        write!(
            f,
            "{} {}",
            amount.currency().code(),
            amount.to_decimal_text()
        )?;
        for (field, value) in self.facts.codes() {
            write!(f, ", {} {value}", field.as_str())?;
        }
        Ok(())
    }
}

/// Why a set of rules is refused with `WLT-1210`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// No rule applies.
    Gap(Box<Example>),
    /// Two rules apply and neither is a special case of the other.
    Overlap {
        /// The case.
        example: Box<Example>,
        /// The first rule.
        first: Code,
        /// The second rule.
        second: Code,
    },
    /// Two parts of one set have the same name.
    SameCode(Code),
    /// A value of this rule contradicts itself, for example a minimum above the maximum.
    Value(Code),
    /// The bands of this rule have a gap or an overlap.
    Bands {
        /// The rule.
        rule: Code,
        /// The case.
        example: Box<Example>,
    },
    /// The fee is above the largest one that the country pack allows.
    FeeAboveLaw {
        /// The case.
        example: Box<Example>,
        /// The fee of the schedule.
        fee: Money,
        /// The largest fee of the pack.
        largest: Money,
    },
    /// A movement costs more than the one that it may not exceed.
    FeeAboveOther {
        /// The case.
        example: Box<Example>,
        /// The fee of the movement.
        fee: Money,
        /// The movement that it may not exceed.
        other: Code,
        /// The fee of that movement.
        other_fee: Money,
    },
    /// A fee rises sooner than the notice allows.
    NoticeTooShort {
        /// A case in which the fee rises.
        example: Box<Example>,
        /// The days of notice that are needed.
        days: u16,
    },
    /// A tax has no amount in a currency in which it can be due.
    TaxWithoutCurrency {
        /// The tax.
        tax: Code,
        /// The currency.
        currency: Currency,
    },
    /// Two places name this tax with different marks, so it could be taken twice.
    TaxFromTwoPlaces(Code),
    /// A limit is less strict than the one of the country pack.
    AboveCountry {
        /// The limit of the institution, product or customer.
        limit: Code,
        /// The limit of the pack.
        country: Code,
        /// The case in which both apply.
        facts: Facts,
    },
    /// The pack of this place is missing.
    PlaceUnknown(Code),
    /// The number of a version, or its start, is not after the one before.
    VersionOrder,
    /// The rules distinguish more cases than can be checked.
    TooManyCases,
    /// An amount leaves the range that can be calculated.
    Range(MoneyError),
}

impl From<MoneyError> for Finding {
    fn from(error: MoneyError) -> Self {
        Self::Range(error)
    }
}

impl From<Finding> for PricingError {
    fn from(finding: Finding) -> Self {
        Self::Refused(PricingRefusal::RuleSetInvalid(Box::new(finding)))
    }
}

struct Shown(Money);

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_decimal_text())
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gap(example) => write!(f, "no rule applies to {example}"),
            Self::Overlap {
                example,
                first,
                second,
            } => {
                write!(f, "{first} and {second} both apply to {example}")
            }
            Self::SameCode(code) => write!(f, "{code} stands there twice"),
            Self::Value(code) => write!(f, "{code} has a value that is not possible"),
            Self::Bands { rule, example } => {
                write!(f, "the bands of {rule} do not fit at {example}")
            }
            Self::FeeAboveLaw {
                example,
                fee,
                largest,
            } => {
                write!(
                    f,
                    "{example}: {} above the legal {}",
                    Shown(*fee),
                    Shown(*largest)
                )
            }
            Self::FeeAboveOther {
                example,
                fee,
                other,
                other_fee,
            } => {
                write!(
                    f,
                    "{example}: {} against {} for {other}",
                    Shown(*fee),
                    Shown(*other_fee)
                )
            }
            Self::NoticeTooShort { example, days } => {
                write!(
                    f,
                    "the fee rises for {example}, which needs {days} days of notice"
                )
            }
            Self::TaxWithoutCurrency { tax, currency } => {
                write!(f, "{tax} has no amount in {}", currency.code())
            }
            Self::TaxFromTwoPlaces(tax) => write!(f, "{tax} would be taken for two places"),
            Self::AboveCountry {
                limit,
                country,
                facts,
            } => {
                write!(f, "{limit} is less strict than {country}")?;
                facts
                    .codes()
                    .try_for_each(|(field, value)| write!(f, ", {} {value}", field.as_str()))
            }
            Self::PlaceUnknown(place) => write!(f, "there is no pack of {place}"),
            Self::VersionOrder => f.write_str("the version does not follow the one before"),
            Self::TooManyCases => f.write_str("the rules distinguish too many cases"),
            Self::Range(error) => write!(f, "{error}"),
        }
    }
}

impl Example {
    /// The movement type of the case, if it matters.
    #[must_use]
    pub fn movement_type(&self) -> Option<&Code> {
        self.facts.code(CodeField::MovementType)
    }
}
