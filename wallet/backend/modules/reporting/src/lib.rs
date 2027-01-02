// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reporting.
//!
//! Other modules see [`ReportApi`], its types and [`ReportError`]. The operations stand in
//! `docs/modules/reporting.md`.

mod cash;
mod catalogue;
mod definition;
mod delivered;
mod delivery;
mod figures;
mod general_ledger;
mod intake;
mod interface;
mod jobs;
mod model;
mod module;
mod ports;
mod queries;
mod readmodel;
mod render;
mod returns;
mod rights;
mod runs;
mod seal;
mod submit;
mod suspicious;
mod views;
mod warehouse;
pub use warehouse::{EXTRACT_COLUMNS, EXTRACT_SCHEMA};
mod worker;
mod yearly;

pub use catalogue::{DATA_SETS, DataSet, Field, FieldType};
pub use definition::{Definition, Template, check};
pub use delivered::delivered;
pub use interface::*;
pub use jobs::Pass;
pub use model::Fault;
pub use module::{Outside, ReportModule};
pub use ports::{
    Alert, Alerts, Answer, Books, Cases, CheckRule, Configuration, DayExport, Delivery, Due, Files,
    GlMapping, GlTotal, Obligation, Residence, RuleTest, Scheduled, Sent, Settings, Staff,
    Suspicion, Unavailable, WarehouseMode,
};
pub use ports::{CashReport, Statements, YearlyStatement};
pub use readmodel::{Applied, Fact, Total, age, apply, totals};
pub use seal::{FileKey, PseudonymKey};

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
    Migration::new(
        313,
        "0313_reporting_model",
        include_str!("../../../migrations/0313_reporting_model.sql"),
    ),
    Migration::new(
        314,
        "0314_reporting_work",
        include_str!("../../../migrations/0314_reporting_work.sql"),
    ),
    Migration::new(
        315,
        "0315_reporting_returns",
        include_str!("../../../migrations/0315_reporting_returns.sql"),
    ),
    Migration::new(
        316,
        "0316_reporting_jobs",
        include_str!("../../../migrations/0316_reporting_jobs.sql"),
    ),
    Migration::new(
        317,
        "0317_reporting_suspicious",
        include_str!("../../../migrations/0317_reporting_suspicious.sql"),
    ),
    Migration::new(
        318,
        "0318_reporting_deliveries",
        include_str!("../../../migrations/0318_reporting_deliveries.sql"),
    ),
    Migration::new(
        464,
        "0464_report_extract_late",
        include_str!("../../../migrations/0464_report_extract_late.sql"),
    ),
    Migration::new(
        465,
        "0465_report_cash_and_charges",
        include_str!("../../../migrations/0465_report_cash_and_charges.sql"),
    ),
    Migration::new(
        543,
        "0543_reporting_parts",
        include_str!("../../../migrations/0543_reporting_parts.sql"),
    ),
];

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "report"
);

kit_events::published!(ReportEvent: source = "reporting", module = crate::Storage, subscribers = []);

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
