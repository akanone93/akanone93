// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Financial Insights.
//!
//! Other modules see [`InsightApi`], its types and [`InsightError`]. The operations stand in
//! `docs/modules/insights.md`.

mod interface;
mod module;
mod queries;

pub use interface::*;
pub use module::InsightModule;

use kit_db::Migration;
use kit_errors::codes::insights::Insights as Codes;
use kit_money::Money;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[Migration::new(
    300,
    "0300_insights",
    include_str!("../../../migrations/0300_insights.sql"),
)];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum InsightError(Codes) {
        /// No consent, or deletion running.
        ConsentRequired = CONSENT_REQUIRED, FailedPrecondition, No;
        /// Still building, or too little history.
        NotReady = NOT_READY, FailedPrecondition, NewIntention;
        /// Duplicate or too many budgets.
        BudgetConflict { largest: u32 } = BUDGET_CONFLICT, AlreadyExists, No;
        /// Parts do not add up, or not a cash withdrawal.
        SplitInvalid { amount: Money } = SPLIT_INVALID, InvalidArgument, No;
        /// No consent for the bureau.
        BureauConsentRequired = BUREAU_CONSENT_REQUIRED, FailedPrecondition, No;
        /// Views of the month used.
        ScoreLimit = SCORE_LIMIT, FailedPrecondition, No;
        /// Test set below 90%.
        RulesBelowQuality = RULES_BELOW_QUALITY, FailedPrecondition, No;
        /// Bureau down or slow.
        ScoreUnavailable = SCORE_UNAVAILABLE, Unavailable, NewIntention;
    }
}

/// The checks that every implementation of [`InsightApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use kit_errors::Code;
    use kit_errors::codes::insights::Insights;

    use crate::{CASES, InsightError, OPERATIONS};

    /// `WLT-2356` refuses a new version of the rules, which no operation takes in
    /// (`INS-015`): the module does it when the version is delivered.
    const ELSEWHERE: &[Code] = &[Insights::RULES_BELOW_QUALITY.code()];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, InsightError>(bench, OPERATIONS, CASES, ELSEWHERE).await
    }
}
