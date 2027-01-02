// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Risk, Fraud and Money-Laundering Checks.
//!
//! Other modules see [`RiskApi`], its types and [`RiskError`]. The operations stand in
//! `docs/modules/risk.md`.

mod case_view;
mod case_work;
mod cases;
mod condition;
mod decide;
mod decide_case;
mod due;
mod events;
mod facts;
mod fault;
mod follow;
mod fraud_register;
mod info;
mod interface;
mod judge;
mod keep;
mod late;
mod lists;
mod module;
mod monitor;
mod name;
mod nightly;
mod once;
mod own;
mod packs;
mod ports;
mod protect;
mod quality;
mod queries;
mod rating;
mod rating_ops;
mod release;
mod report;
mod rules;
mod screen;
mod settings;
mod signals;
mod trial;
mod upkeep;

pub use events::Incoming;
pub use fraud_register::ReportedAccount;
pub use interface::*;
pub use module::RiskModule;
pub use nightly::Rechecked;
pub use packs::Packs;
pub use ports::{Later, Ports};
pub use rating::Profile;
pub use release::{Basis, Release, RuleVersion, Signature};
pub use rules::{Catalog, Fault as RuleFault, RuleLimits, RuleSet};
pub use screen::{Person, ScreenAnswer};
pub use settings::{CaseTimes, Factor, Keeping, Monitoring, RatingSettings, Settings};
pub use signals::Observation;

use kit_db::Migration;
use kit_errors::codes::risk::Risk as Codes;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "risk"
);

kit_events::published!(RiskEvent: source = "risk", module = crate::Storage, subscribers = [
    "movement" => ["risk.movementReleased.v1", "risk.movementRejected.v1"],
    "onboarding" => ["risk.partyRatingChanged.v1"],
    "reporting" => [
        "risk.decisionTaken.v1",
        "risk.caseOpened.v1",
        "risk.caseClosed.v1",
        "risk.partyRatingChanged.v1",
        "risk.alertRaised.v1",
    ],
    "trust" => ["risk.caseClosed.v1"],
    "messages" => ["risk.informationRequested.v1"],
]);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        140,
        "0140_risk",
        include_str!("../../../migrations/0140_risk.sql"),
    ),
    Migration::new(
        141,
        "0141_risk_upkeep",
        include_str!("../../../migrations/0141_risk_upkeep.sql"),
    ),
    Migration::new(
        142,
        "0142_risk_rules",
        include_str!("../../../migrations/0142_risk_rules.sql"),
    ),
    Migration::new(
        143,
        "0143_risk_screening",
        include_str!("../../../migrations/0143_risk_screening.sql"),
    ),
    Migration::new(
        144,
        "0144_risk_faults",
        include_str!("../../../migrations/0144_risk_faults.sql"),
    ),
    Migration::new(
        145,
        "0145_risk_rating",
        include_str!("../../../migrations/0145_risk_rating.sql"),
    ),
    Migration::new(
        146,
        "0146_risk_cases",
        include_str!("../../../migrations/0146_risk_cases.sql"),
    ),
    Migration::new(
        147,
        "0147_risk_requests_kept",
        include_str!("../../../migrations/0147_risk_requests_kept.sql"),
    ),
    Migration::new(
        384,
        "0384_risk_case_opening",
        include_str!("../../../migrations/0384_risk_case_opening.sql"),
    ),
    Migration::new(
        421,
        "0421_risk_quality",
        include_str!("../../../migrations/0421_risk_quality.sql"),
    ),
    Migration::new(
        423,
        "0423_risk_deadline_recheck",
        include_str!("../../../migrations/0423_risk_deadline_recheck.sql"),
    ),
    Migration::new(
        462,
        "0462_risk_alert_time",
        include_str!("../../../migrations/0462_risk_alert_time.sql"),
    ),
    Migration::new(
        467,
        "0467_risk_joined_parties",
        include_str!("../../../migrations/0467_risk_joined_parties.sql"),
    ),
    Migration::new(
        502,
        "0502_risk_rescreen_time",
        include_str!("../../../migrations/0502_risk_rescreen_time.sql"),
    ),
    Migration::new(
        522,
        "0522_risk_fraud_register",
        include_str!("../../../migrations/0522_risk_fraud_register.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum RiskError(Codes) {
        /// No decision within `risk.decisionDeadline`.
        DecisionNotAvailable = DECISION_NOT_AVAILABLE, Unavailable, After(core::time::Duration::from_secs(1));
        /// A check of `RSK-020` failed; rule and condition are named.
        RuleSetInvalid = RULE_SET_INVALID, InvalidArgument, No;
        /// Trial result or silent run is missing; the earliest time is named.
        RulesNotReady = RULES_NOT_READY, FailedPrecondition, No;
        /// `refuse` for an act that is not a movement.
        ActNotPossible = ACT_NOT_POSSIBLE, FailedPrecondition, No;
        /// Subject, reason, owner or end is missing, or the end is too far ahead.
        ListEntryInvalid = LIST_ENTRY_INVALID, InvalidArgument, No;
        /// Own case, case of a relation, or an act prepared by the same person.
        ConflictOfInterest = CONFLICT_OF_INTEREST, PermissionDenied, No;
        /// `hold` for an act that is not a movement.
        ActInReview = ACT_IN_REVIEW, FailedPrecondition, No;
        /// The person decides a case that they have not claimed.
        CaseNotAssigned = CASE_NOT_ASSIGNED, FailedPrecondition, No;
        /// Reasoning or evidence that the kind needs is missing.
        ReasoningMissing = REASONING_MISSING, FailedPrecondition, No;
        /// Release of a payment whose screening is not decided.
        ScreeningNotClear = SCREENING_NOT_CLEAR, FailedPrecondition, No;
        /// Wrong type, too large, or harmful content found.
        FileNotAccepted = FILE_NOT_ACCEPTED, InvalidArgument, No;
        /// An answer to a request that has ended.
        RequestClosed = REQUEST_CLOSED, FailedPrecondition, No;
        /// A condition of `RSK-098` is missing.
        AmountNotKept = AMOUNT_NOT_KEPT, FailedPrecondition, No;
        /// Less protection without valid evidence.
        EvidenceMissing = EVIDENCE_MISSING, PermissionDenied, No;
    }
}

/// The checks that every implementation of [`RiskApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, Codes, OPERATIONS, RiskError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        // The asking modules give these two: no operation of this module decides for them.
        let elsewhere = [Codes::ACT_NOT_POSSIBLE.code(), Codes::ACT_IN_REVIEW.code()];
        run_all::<_, RiskError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
