// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The refusals as the interface gives them.

use kit_errors::codes::pricing_limits::PricingLimits as Codes;
use kit_ids::Instant;
use kit_money::Money;

kit_contract::module_errors! {
    /// Why prices and limits refuse. Nothing is stored when they do.
    pub enum PricingError(Codes) {
        /// Above the maximum for one payment.
        LimitPerPayment { largest: Money } = limit_per_payment(largest), FailedPrecondition, NewIntention;
        /// The sum of the period is reached.
        LimitPeriodAmount { remaining: Money, resets_at: Instant } = limit_period_amount(remaining, resets_at), FailedPrecondition, NewIntention;
        /// The number of the period is reached.
        LimitPeriodCount { allowed: u32, resets_at: Instant } = limit_period_count(allowed, resets_at), FailedPrecondition, NewIntention;
        /// The own balance would become too high.
        BalanceLimit = BALANCE_LIMIT, FailedPrecondition, NewIntention;
        /// The receiver cannot receive this amount.
        ReceiverLimit = RECEIVER_LIMIT, FailedPrecondition, NewIntention;
        /// No usable rate.
        RateNotAvailable = RATE_NOT_AVAILABLE, FailedPrecondition, NewIntention;
        /// No fee rule applies.
        NoFeeRule = NO_FEE_RULE, FailedPrecondition, NewIntention;
        /// The own limit of the customer is reached.
        OwnLimit = OWN_LIMIT, FailedPrecondition, NewIntention, "security/limits";
        /// A higher own limit has not started.
        RaiseWaiting = RAISE_WAITING, FailedPrecondition, NewIntention, "security/limits";
        /// A set of rules has a gap, an overlap or a value beyond the country pack.
        RuleSetInvalid = RULE_SET_INVALID, InvalidArgument, No;
        /// Below the smallest amount of one payment.
        BelowMinimum { smallest: Money } = below_minimum(smallest), FailedPrecondition, NewIntention;
    }
}
