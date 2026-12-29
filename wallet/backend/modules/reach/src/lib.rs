// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reach.
//!
//! Other modules see [`ReachApi`], its types and [`ReachError`]. The operations stand in
//! `docs/modules/reach.md`.

mod access;
pub mod calendar;
mod closure;
mod fault;
pub mod format;
pub mod forms;
mod interface;
pub mod languages;
pub mod measures;
mod module;
pub mod names;
mod once;
mod preferences;
mod queries;
pub mod script;
mod settings;
mod tell;
pub mod texts;
pub mod ussd;
pub mod window;

pub use interface::*;
pub use module::ReachModule;
pub use settings::{
    BoardApproval, Configuration, GapSettings, LanguageEntry, Offering, UssdSettings,
    WindowProduct, WindowSettings,
};

use kit_db::Migration;
use kit_errors::codes::reach::Reach as Codes;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "reach"
);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        320,
        "0320_reach",
        include_str!("../../../migrations/0320_reach.sql"),
    ),
    Migration::new(
        321,
        "0321_reach_preference",
        include_str!("../../../migrations/0321_reach_preference.sql"),
    ),
    Migration::new(
        322,
        "0322_reach_preferences",
        include_str!("../../../migrations/0322_reach_preferences.sql"),
    ),
    Migration::new(
        323,
        "0323_reach_texts",
        include_str!("../../../migrations/0323_reach_texts.sql"),
    ),
    Migration::new(
        324,
        "0324_reach_contracts",
        include_str!("../../../migrations/0324_reach_contracts.sql"),
    ),
    Migration::new(
        325,
        "0325_reach_window",
        include_str!("../../../migrations/0325_reach_window.sql"),
    ),
    Migration::new(
        326,
        "0326_reach_measures",
        include_str!("../../../migrations/0326_reach_measures.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[&[kit_db::Checked]] = &[
    queries::ALL,
    queries::TEXT_QUERIES,
    queries::CONTRACT_QUERIES,
    queries::WINDOW_QUERIES,
    queries::MEASURE_QUERIES,
];

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

use kit_contract::Code;

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum ReachError(Codes) {
        /// Unknown or not offered.
        LanguageNotOffered = LANGUAGE_NOT_OFFERED, InvalidArgument, No;
        /// Missing, too long or wrong placeholder.
        TextIncomplete = TEXT_INCOMPLETE, FailedPrecondition, No;
        /// No valid approval document.
        ContractApprovalMissing = CONTRACT_APPROVAL_MISSING, FailedPrecondition, No;
        /// Merchant category blocked in the window.
        CategoryNotPermitted = CATEGORY_NOT_PERMITTED, FailedPrecondition, No;
        /// Open interest-bearing products.
        WindowSwitchBlocked { products: Vec<Code> } = WINDOW_SWITCH_BLOCKED, FailedPrecondition, No;
        /// A page breaks a length or choice rule.
        MenuTooLong = MENU_TOO_LONG, FailedPrecondition, No;
        /// Not allowed or no opt-in.
        UssdNotEnabled = USSD_NOT_ENABLED, PermissionDenied, No;
        /// A function not possible on USSD.
        UssdNotAvailable = USSD_NOT_AVAILABLE, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`ReachApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, ReachError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, ReachError>(bench, OPERATIONS, CASES, &[]).await
    }
}
