// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Financial Insights.
//!
//! Other modules see [`InsightApi`], its types and [`InsightError`]. The operations stand in
//! `docs/modules/insights.md`.

mod bounds;
mod budget_data;
mod budgets;
mod calendar;
mod category;
mod correct;
mod entries;
mod export;
mod fault;
mod forecast;
mod gate;
mod interface;
mod module;
mod once;
mod operation;
mod outlook;
mod overview;
mod periods;
mod ports;
mod privacy;
mod project;
mod quality;
mod queries;
mod recurring;
mod recurring_data;
mod rules;
mod score;
mod settings;
mod spending;
mod summary;
mod sync;
mod tips;
mod year;

pub use category::{CategoryRules, Sample, TREE};
pub use fault::Fault;
pub use interface::*;
pub use module::InsightModule;
pub use operation::Passed;
pub use ports::{
    Answer, Balance, BureauReport, Consented, Counterparty, Direction, Entry, EntryKind, EntryPage,
    EntryState, Holding, Others, OwnAccount, Source, Unavailable, Unjoined, Upcoming,
    UpcomingSource,
};
pub use privacy::Swept;
pub use score::FACTOR_CODES;
pub use settings::Settings;
pub use sync::Synced;
pub use tips::{TipKind, TipRule, TipRules};

use kit_db::Migration;
kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "insight"
);
use kit_errors::codes::insights::Insights as Codes;
use kit_money::Money;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        300,
        "0300_insights",
        include_str!("../../../migrations/0300_insights.sql"),
    ),
    Migration::new(
        301,
        "0301_insights_categories",
        include_str!("../../../migrations/0301_insights_categories.sql"),
    ),
    Migration::new(
        302,
        "0302_insights_budgets",
        include_str!("../../../migrations/0302_insights_budgets.sql"),
    ),
    Migration::new(
        305,
        "0305_insights_recurring",
        include_str!("../../../migrations/0305_insights_recurring.sql"),
    ),
    Migration::new(
        306,
        "0306_insights_forecast",
        include_str!("../../../migrations/0306_insights_forecast.sql"),
    ),
    Migration::new(
        307,
        "0307_insights_score",
        include_str!("../../../migrations/0307_insights_score.sql"),
    ),
    Migration::new(
        308,
        "0308_insights_tips",
        include_str!("../../../migrations/0308_insights_tips.sql"),
    ),
    Migration::new(
        309,
        "0309_insights_operation",
        include_str!("../../../migrations/0309_insights_operation.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_events::published!(InsightEvent: source = "insights", module = crate::Storage, subscribers = [
    "messages" => [
        "insight.balanceWarning.v1",
        "insight.budgetReached.v1",
        "insight.priceIncreased.v1",
    ],
]);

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
    kit_db::module!(
        /// The storage of the module, to which its events belong.
        pub Storage = "insight"
    );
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
