// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why this module refuses.

use kit_db::DbError;
use kit_errors::codes::pricing_limits::PricingLimits as Codes;
use kit_errors::{Class, ModuleError, Retry, Statement};
use kit_ids::Instant;
use kit_money::{Money, MoneyError};

use crate::finding::Finding;
use crate::limit::Scope;
use crate::{Code, Side};

/// Everything that keeps an operation of this module from its answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PricingError {
    /// A rule refuses; the caller sees its code.
    #[error("{0}")]
    Refused(PricingRefusal),
    /// A field of the request is missing or not known here.
    #[error("the field {field} is missing or not allowed")]
    Request {
        /// The field as the document names it.
        field: &'static str,
    },
    /// The entity does not exist or belongs to someone else.
    #[error("not found")]
    NotFound,
    /// The movement or value was changed meanwhile, or is in a state that does not allow this.
    #[error("changed meanwhile")]
    ChangedMeanwhile,
    /// A calculation left the range of an amount, or an amount was not allowed.
    #[error("calculation refused: {0}")]
    Money(#[from] MoneyError),
    /// The database did not do what was asked.
    #[error("database: {0}")]
    Db(#[from] DbError),
}

impl From<PricingRefusal> for PricingError {
    fn from(refusal: PricingRefusal) -> Self {
        Self::Refused(refusal)
    }
}

/// The refusals with a code of this module.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PricingRefusal {
    /// A limit refuses.
    #[error("the limit {} refuses", .0.limit)]
    Limit(Box<LimitRefusal>),
    /// The amount is below the smallest one of one payment.
    #[error("below the smallest amount")]
    BelowMinimum {
        /// The smallest amount that is possible.
        smallest: Money,
    },
    /// There is no usable rate.
    #[error("no usable rate")]
    RateNotAvailable,
    /// No fee rule applies, or the movement cannot bear its fee.
    #[error("no fee rule applies")]
    NoFeeRule,
    /// A set of rules has a gap, an overlap or a value beyond the country pack.
    #[error("rules refused: {0}")]
    RuleSetInvalid(Box<Finding>),
}

/// Which limit refuses and what is still possible. For a receiver it holds no amount, so that a
/// sender cannot learn anything about the receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitRefusal {
    /// The name of the limit.
    pub limit: Code,
    /// Whose counter was used.
    pub scope: Scope,
    /// The movement that was refused.
    pub movement_type: Code,
    /// Whether the limit belongs to the sender or to the receiver.
    pub side: Side,
    /// What was reached.
    pub reached: Reached,
}

/// What a limit had reached when it refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reached {
    /// More, or less, than one payment may be; also a sum without an end of its period.
    Payment {
        /// The largest amount that is possible.
        largest: Money,
    },
    /// The sum of the period.
    Amount {
        /// What is still possible.
        remaining: Money,
        /// The time from which more is possible.
        resets_at: Instant,
    },
    /// The number of movements or receivers of the period.
    Count {
        /// The number that the limit allows.
        allowed: u32,
        /// The time from which more is possible.
        resets_at: Instant,
    },
    /// The own balance would become too high.
    OwnBalance,
    /// The receiver cannot receive this amount.
    Receiver,
    /// The own limit of the customer.
    OwnLimit {
        /// What is still possible under it.
        remaining: Money,
    },
    /// The own limit, while a higher one waits that would allow the payment.
    RaiseWaiting {
        /// The time from which it applies.
        starts_at: Instant,
    },
}

impl ModuleError for PricingRefusal {
    type Code = Codes;

    fn statement(&self) -> Statement<Codes> {
        let refused = |code, next_step| Statement {
            code,
            class: Class::FailedPrecondition,
            retry: Retry::NewIntention,
            next_step,
        };
        match self {
            Self::Limit(refusal) => match refusal.reached {
                Reached::Payment { largest } => refused(Codes::limit_per_payment(largest), None),
                Reached::Amount {
                    remaining,
                    resets_at,
                } => refused(Codes::limit_period_amount(remaining, resets_at), None),
                Reached::Count { allowed, resets_at } => {
                    refused(Codes::limit_period_count(allowed, resets_at), None)
                }
                Reached::OwnBalance => refused(Codes::BALANCE_LIMIT, None),
                Reached::Receiver => refused(Codes::RECEIVER_LIMIT, None),
                Reached::OwnLimit { .. } => refused(Codes::OWN_LIMIT, Some("security/limits")),
                Reached::RaiseWaiting { .. } => {
                    refused(Codes::RAISE_WAITING, Some("security/limits"))
                }
            },
            Self::BelowMinimum { smallest } => refused(Codes::below_minimum(*smallest), None),
            Self::RateNotAvailable => refused(Codes::RATE_NOT_AVAILABLE, None),
            Self::NoFeeRule => refused(Codes::NO_FEE_RULE, None),
            Self::RuleSetInvalid(_) => Statement {
                code: Codes::RULE_SET_INVALID,
                class: Class::InvalidArgument,
                retry: Retry::No,
                next_step: None,
            },
        }
    }
}
