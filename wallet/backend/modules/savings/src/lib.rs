// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Savings, Groups and Insurance.
//!
//! Other modules see [`SavingsApi`], its types and [`SavingsError`]. The operations stand in
//! `docs/modules/savings.md`.

mod claims;
mod closure;
mod common;
mod deposit_jobs;
mod deposit_row;
mod deposits;
mod fault;
pub mod forms;
mod goal_change;
mod goal_money;
mod goals;
mod group;
mod group_jobs;
mod group_money;
mod group_view;
mod holdings;
mod insurance;
mod insurance_jobs;
mod insurance_row;
mod insurer;
mod interest;
mod interface;
mod module;
mod ports;
mod posting;
mod private;
mod queries;
mod rules;
mod runs;
mod statement;
mod tell;
mod terms;
mod uses;

pub use claims::{InsurerPayment, InsurerReference};
pub use goal_money::{AtSubmission, GoalMovement};
pub use group_jobs::GroupContribution;
pub use insurer::{
    Cancellation, ClaimFacts, ClaimReport, ClaimSent, Cover, CoverState, HoldingTransaction,
    InsuranceProduct, Offer,
};
pub use interest::{Overflow, Posting, accrue, decimal_text, posting, terms_on, year_days};
pub use interface::*;
pub use module::SavingsModule;
pub use ports::{
    Answer, GroupPart, GroupSettings, Holding, Mandate, MoveKind, Moved, Outside, ProviderState,
    Settings, Transfer, Unanswered, WalletFacts, WalletRole,
};
pub use runs::{IncomeOrigin, Seen};
pub use terms::{DayCount, ProductTerms, Protection, Tier};

kit_db::module!(
    /// The module of this crate.
    pub Storage = "savings"
);

use kit_db::Migration;
use kit_errors::codes::savings::Savings as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        260,
        "0260_savings",
        include_str!("../../../migrations/0260_savings.sql"),
    ),
    Migration::new(
        261,
        "0261_savings_repairs",
        include_str!("../../../migrations/0261_savings_repairs.sql"),
    ),
    Migration::new(
        262,
        "0262_savings_rules",
        include_str!("../../../migrations/0262_savings_rules.sql"),
    ),
    Migration::new(
        263,
        "0263_savings_interest",
        include_str!("../../../migrations/0263_savings_interest.sql"),
    ),
    Migration::new(
        264,
        "0264_savings_deposits",
        include_str!("../../../migrations/0264_savings_deposits.sql"),
    ),
    Migration::new(
        265,
        "0265_savings_groups",
        include_str!("../../../migrations/0265_savings_groups.sql"),
    ),
    Migration::new(
        266,
        "0266_savings_group_money",
        include_str!("../../../migrations/0266_savings_group_money.sql"),
    ),
    Migration::new(
        267,
        "0267_savings_group_ends",
        include_str!("../../../migrations/0267_savings_group_ends.sql"),
    ),
    Migration::new(
        268,
        "0268_savings_insurance",
        include_str!("../../../migrations/0268_savings_insurance.sql"),
    ),
    Migration::new(
        526,
        "0526_savings_stops",
        include_str!("../../../migrations/0526_savings_stops.sql"),
    ),
    Migration::new(
        542,
        "0542_savings_final",
        include_str!("../../../migrations/0542_savings_final.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum SavingsError(Codes) {
        /// Too many goals.
        GoalCount = GOAL_COUNT, FailedPrecondition, No;
        /// Withdrawal while locked.
        GoalLocked = GOAL_LOCKED, FailedPrecondition, No;
        /// Closing with money.
        GoalNotEmpty = GOAL_NOT_EMPTY, FailedPrecondition, No;
        /// Choice after the last day.
        MaturityTooLate = MATURITY_TOO_LATE, FailedPrecondition, No;
        /// Terms forbid or minimum breached.
        PartialNotAllowed = PARTIAL_NOT_ALLOWED, FailedPrecondition, No;
        /// State does not allow the action.
        DepositState = DEPOSIT_STATE, FailedPrecondition, No;
        /// Product, amount or term not offered.
        TermsNotAvailable = TERMS_NOT_AVAILABLE, FailedPrecondition, No;
        /// Members, roles or rules missing.
        GroupRulesInvalid = GROUP_RULES_INVALID, FailedPrecondition, No;
        /// Person may not do this in the group.
        NotGroupAllowed = NOT_GROUP_ALLOWED, FailedPrecondition, No;
        /// Change while a payout is open.
        GroupPayoutRunning = GROUP_PAYOUT_RUNNING, FailedPrecondition, NewIntention;
        /// State does not allow the action.
        GroupState = GROUP_STATE, FailedPrecondition, No;
        /// Request above what is free.
        GroupFunds = GROUP_FUNDS, FailedPrecondition, No;
        /// Group balance maximum.
        GroupLimit = GROUP_LIMIT, FailedPrecondition, No;
        /// Staff stopped payouts.
        GroupFrozen = GROUP_FROZEN, FailedPrecondition, No;
        /// Quote too old.
        InsuranceQuoteExpired = INSURANCE_QUOTE_EXPIRED, FailedPrecondition, NewIntention;
        /// Terms do not allow.
        PolicyNotCancellable = POLICY_NOT_CANCELLABLE, FailedPrecondition, No;
        /// Policy not covering the date.
        ClaimNotAllowed = CLAIM_NOT_ALLOWED, FailedPrecondition, No;
        /// A request with the provider is open.
        ProviderPending = PROVIDER_PENDING, FailedPrecondition, NewIntention;
    }
}

/// The checks that every implementation of [`SavingsApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, SavingsError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, SavingsError>(bench, OPERATIONS, CASES, &[]).await
    }
}
