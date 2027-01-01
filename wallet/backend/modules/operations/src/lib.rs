// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Operations.
//!
//! Other modules see [`OpsApi`], its types and [`OpsError`]. The operations stand in
//! `docs/modules/operations.md`.

mod access;
mod action;
mod adjust;
mod adjust_view;
mod approve;
mod audit;
mod books;
mod bulk;
mod daily;
mod decide;
mod entry;
mod export;
mod fault;
mod files;
mod filters;
mod foreign;
mod help;
mod interface;
mod module;
mod once;
mod peers;
mod ports;
mod queries;
mod queue;
mod reads;
mod search;
mod sensitive;
mod sign;
mod system;
mod tick;
mod view;
mod work;

pub use adjust_view::{AdjustmentLine, ReportRow};
pub use books::{Account, Books, journal};
pub use daily::Daily;
pub use files::{Files, Sheet};
pub use foreign::{ForeignEntry, Restriction};
pub use help::{Help, HelpFact};
pub use interface::*;
pub use module::OpsModule;
pub use peers::{
    ActFault, ActionCall, Criterion, DecisionCall, Down, PeerFault, Peers, Root, StaffAct,
    StaffOutcome, Visibility,
};
pub use ports::{Alarms, Record, Watch};
pub use sensitive::actions;
pub use system::{System, SystemValue};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "operations"
);
kit_events::published!(OpsEvent: source = "operations", module = crate::Storage, subscribers = [
    "messages" => ["ops.customerOpened.v1"],
    "reporting" => ["ops.itemDecided.v1", "ops.itemOverdue.v1"],
]);

use kit_db::Migration;
use kit_errors::codes::operations::Operations as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        280,
        "0280_operations",
        include_str!("../../../migrations/0280_operations.sql"),
    ),
    Migration::new(
        281,
        "0281_operations_requests",
        include_str!("../../../migrations/0281_operations_requests.sql"),
    ),
    Migration::new(
        282,
        "0282_operations_audit",
        include_str!("../../../migrations/0282_operations_audit.sql"),
    ),
    Migration::new(
        283,
        "0283_operations_views",
        include_str!("../../../migrations/0283_operations_views.sql"),
    ),
    Migration::new(
        284,
        "0284_operations_actions",
        include_str!("../../../migrations/0284_operations_actions.sql"),
    ),
    Migration::new(
        285,
        "0285_operations_work",
        include_str!("../../../migrations/0285_operations_work.sql"),
    ),
    Migration::new(
        286,
        "0286_operations_decisions",
        include_str!("../../../migrations/0286_operations_decisions.sql"),
    ),
    Migration::new(
        287,
        "0287_operations_delivery",
        include_str!("../../../migrations/0287_operations_delivery.sql"),
    ),
    Migration::new(
        288,
        "0288_operations_adjustments",
        include_str!("../../../migrations/0288_operations_adjustments.sql"),
    ),
    Migration::new(
        289,
        "0289_operations_work",
        include_str!("../../../migrations/0289_operations_work.sql"),
    ),
    Migration::new(
        422,
        "0422_operations_filters",
        include_str!("../../../migrations/0422_operations_filters.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum OpsError(Codes) {
        /// Value is not an accepted exact value.
        SearchNotExact = SEARCH_NOT_EXACT, InvalidArgument, No;
        /// Daily search limit reached.
        SearchLimit = SEARCH_LIMIT, ResourceExhausted, No;
        /// No reason, or no matching open item.
        ViewReasonInvalid = VIEW_REASON_INVALID, FailedPrecondition, No;
        /// View older than its lifetime.
        ViewExpired = VIEW_EXPIRED, FailedPrecondition, No;
        /// Own, relative or colleague record.
        OwnOrRelatedRecord = OWN_OR_RELATED_RECORD, PermissionDenied, No;
        /// Protected person without the right.
        ProtectedRecord = PROTECTED_RECORD, PermissionDenied, No;
        /// Content or subject changed, or proposal lapsed.
        ProposalStale = PROPOSAL_STALE, FailedPrecondition, No;
        /// Held by another person.
        ItemClaimed { role: kit_contract::Code } = ITEM_CLAIMED, FailedPrecondition, No;
        /// Own subject, own earlier decision or self-approval.
        OwnDecision = OWN_DECISION, PermissionDenied, No;
        /// Pair, balance, evidence or case missing.
        AdjustmentInvalid = ADJUSTMENT_INVALID, FailedPrecondition, No;
        /// Available balance too low.
        AdjustmentFunds = ADJUSTMENT_FUNDS, FailedPrecondition, No;
        /// Return, refund or reversal fits.
        UseOtherCorrection = USE_OTHER_CORRECTION, FailedPrecondition, No;
        /// Personal data in a shift note.
        NoteHasCustomerData = NOTE_HAS_CUSTOMER_DATA, FailedPrecondition, No;
        /// Training mode asked in `live`.
        TrainingNotHere = TRAINING_NOT_HERE, FailedPrecondition, No;
        /// Expired or another person.
        ExportNotAvailable = EXPORT_NOT_AVAILABLE, FailedPrecondition, No;
        /// Assisted service without proof of presence.
        CustomerNotPresent = CUSTOMER_NOT_PRESENT, FailedPrecondition, No;
        /// The own entry of the amount is missing, or the tries are used up.
        AmountNotConfirmed = AMOUNT_NOT_CONFIRMED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`OpsApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, OpsError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, OpsError>(bench, OPERATIONS, CASES, &[]).await
    }
}
