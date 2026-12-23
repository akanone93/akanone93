// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fees, taxes, commission, exchange rates and limits.
//!
//! Other modules see `PricingApi`, its types and [`PricingError`]. Trait, types and the table of
//! operations are generated from `docs/modules/pricing-limits.md` and
//! `proto/wallet/v1/pricing_limits.proto`.

mod interface;

pub use interface::*;

use kit_contract::Code;
use kit_errors::codes::pricing_limits::PricingLimits;
use kit_ids::Instant;
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why pricing and limits refuse. Nothing is reserved when they do.
    ///
    /// Every code has the class 422, `RATE_NOT_AVAILABLE` 503. The advice is `after` with the
    /// time of `resets_at` or `starts_at` where an error has one, and `no` for all others. The
    /// next step of `OWN_LIMIT` and `RAISE_WAITING` is `security/limits`.
    pub enum PricingError(PricingLimits) {
        /// Above the maximum for one payment.
        LimitPerPayment { limit_code: Code, largest: Money } = LIMIT_PER_PAYMENT;
        /// The sum of the period is reached.
        LimitPeriodAmount { limit_code: Code, possible: Money, resets_at: Instant } = LIMIT_PERIOD_AMOUNT;
        /// The number of the period is reached.
        LimitPeriodCount { limit_code: Code, maximum: u32, resets_at: Instant } = LIMIT_PERIOD_COUNT;
        /// The own balance would become too high.
        BalanceLimit { limit_code: Code, largest: Money } = BALANCE_LIMIT;
        /// The receiver cannot receive this amount. The sender learns nothing else.
        ReceiverLimit = RECEIVER_LIMIT;
        /// No usable rate for the pair.
        RateNotAvailable = RATE_NOT_AVAILABLE;
        /// No fee rule applies. An alert is raised.
        NoFeeRule = NO_FEE_RULE;
        /// The own limit of the customer is reached; without a time for a single payment.
        OwnLimit { limit_code: Code, possible: Money, resets_at: Option<Instant> } = OWN_LIMIT;
        /// A higher own limit has not started yet.
        RaiseWaiting { starts_at: Instant } = RAISE_WAITING;
        /// A set of rules has a gap or an overlap, or is less strict than the country pack.
        RuleSetInvalid { reason: Code, entry: Code, example: Option<PricingCase> } = RULE_SET_INVALID;
    }
}
