// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reporting.
//!
//! Other modules see [`ReportApi`], its types and [`ReportError`]. The operations stand in
//! `docs/modules/reporting.md`.

mod catalogue;
mod definition;
mod interface;
mod module;
mod queries;
mod readmodel;

pub use catalogue::{DATA_SETS, DataSet, Field, FieldType};
pub use definition::{Definition, check};
pub use interface::*;
pub use module::ReportModule;
pub use readmodel::{Applied, Fact, Total, age, apply, totals};

use kit_db::Migration;
use kit_errors::codes::reporting::Reporting as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        310,
        "0310_reporting",
        include_str!("../../../migrations/0310_reporting.sql"),
    ),
    Migration::new(
        311,
        "0311_reporting_facts",
        include_str!("../../../migrations/0311_reporting_facts.sql"),
    ),
    Migration::new(
        312,
        "0312_reporting_runs",
        include_str!("../../../migrations/0312_reporting_runs.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum ReportError(Codes) {
        /// A definition fails its checks.
        DefinitionInvalid = DEFINITION_INVALID, FailedPrecondition, No;
        /// A data set is older than its limit.
        DataNotCurrent = DATA_NOT_CURRENT, FailedPrecondition, No;
        /// A covered business day is open.
        DayNotClosed = DAY_NOT_CLOSED, FailedPrecondition, No;
        /// Missing right for report or column.
        ReportNotPermitted = REPORT_NOT_PERMITTED, FailedPrecondition, No;
        /// A regulatory check failed.
        CheckRuleFailed = CHECK_RULE_FAILED, FailedPrecondition, No;
        /// Missing mapping or control sum differs.
        GlMappingIncomplete = GL_MAPPING_INCOMPLETE, FailedPrecondition, No;
        /// The file has expired.
        FileExpired = FILE_EXPIRED, FailedPrecondition, No;
        /// Approval or sending not possible in this state.
        SubmissionState = SUBMISSION_STATE, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`ReportApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, ReportError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, ReportError>(bench, OPERATIONS, CASES, &[]).await
    }
}
