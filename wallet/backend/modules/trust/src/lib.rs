// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Security Centre and Protection from Fraud.
//!
//! Other modules see [`TrustApi`], its types and [`TrustError`]. The operations stand in
//! `docs/modules/trust.md`.

mod abilities;
mod asked;
mod change;
mod closing;
mod code;
mod confirm;
mod fault;
mod helper;
mod hints;
mod interface;
mod lift;
mod lift_run;
mod module;
mod notice;
mod once;
mod overview;
mod ports;
mod protect;
mod push;
mod queries;
mod relations;
mod report;
mod report_change;
mod report_end;
mod report_keep;
mod report_plan;
mod report_ports;
mod report_run;
mod report_view;
mod secrets;
mod steps;
mod stop;
mod sweep;
mod tell;
mod trusted;
mod view;
mod warning;
mod wording;

pub use asked::{FirstPaymentRule, TrustedView};
pub use confirm::{Payment, TrustedRule};
pub use hints::counted_hint;
pub use interface::*;
pub use module::{Timing, TrustModule};
pub use ports::{
    Attention, ChangeContent, ChangeProof, Enforcer, LiftContent, LiftProof, NoticeLimits,
    PartyStanding, PhoneStanding, Ports, ProtectionOrder, Protective, QuoteFacts, ServiceLevel,
    Settings, SignedOrder, StepDone, StepOrder, Unjoined, WarningRecord,
};
pub use report_ports::{
    KeepAsk, KeepRules, PaymentFacts, Receiver, ReportAction, ReportDone, ReportOrder, ReportPorts,
    ReportSettings,
};
pub use secrets::Keys;
pub use sweep::SweepFailed;
pub use wording::{
    ForbiddenWords, WarningWording, WordingFault, check_warning_texts, warning_language,
};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "trust"
);

use kit_db::Migration;
use kit_errors::codes::trust::Trust as Codes;

/// Who may close an account asks this module; see `TRS-085`.
pub const CLOSURE_CASES: &str = include_str!("../closure.json");

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        290,
        "0290_trust",
        include_str!("../../../migrations/0290_trust.sql"),
    ),
    Migration::new(
        291,
        "0291_trust_protections",
        include_str!("../../../migrations/0291_trust_protections.sql"),
    ),
    Migration::new(
        292,
        "0292_trust_warnings",
        include_str!("../../../migrations/0292_trust_warnings.sql"),
    ),
    Migration::new(
        293,
        "0293_trust_notices",
        include_str!("../../../migrations/0293_trust_notices.sql"),
    ),
    Migration::new(
        294,
        "0294_trust_reports",
        include_str!("../../../migrations/0294_trust_reports.sql"),
    ),
    Migration::new(
        295,
        "0295_trust_kept",
        include_str!("../../../migrations/0295_trust_kept.sql"),
    ),
    Migration::new(
        296,
        "0296_trust_closing",
        include_str!("../../../migrations/0296_trust_closing.sql"),
    ),
    Migration::new(
        390,
        "0390_trust_lift_begun",
        include_str!("../../../migrations/0390_trust_lift_begun.sql"),
    ),
    Migration::new(
        391,
        "0391_trust_strength",
        include_str!("../../../migrations/0391_trust_strength.sql"),
    ),
    Migration::new(
        392,
        "0392_trust_payment_wait",
        include_str!("../../../migrations/0392_trust_payment_wait.sql"),
    ),
    Migration::new(
        395,
        "0395_trust_notice_read",
        include_str!("../../../migrations/0395_trust_notice_read.sql"),
    ),
    Migration::new(
        398,
        "0398_trust_note_read",
        include_str!("../../../migrations/0398_trust_note_read.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[&[kit_db::Checked]] = &[
    queries::ALL,
    queries::PROTECTIONS,
    queries::WARNINGS,
    queries::NOTICES,
    queries::REPORTS,
];

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum TrustError(Codes) {
        /// `payments` or `exits` not done after 10 s.
        StopNotConfirmed = STOP_NOT_CONFIRMED, Unavailable, No;
        /// Lift or "keep" without a stop.
        NoStop = NO_STOP, FailedPrecondition, No;
        /// `trust.undoTime` has passed or other phone.
        UndoOver = UNDO_OVER, FailedPrecondition, No;
        /// A lift is already running.
        LiftWaiting = LIFT_WAITING, FailedPrecondition, No;
        /// `TRS-019`.
        DeviceTooNew = DEVICE_TOO_NEW, PermissionDenied, No;
        /// `TRS-015`, `TRS-081`.
        HelperRefused = HELPER_REFUSED, PermissionDenied, No;
        /// `TRS-031`: level, number, same person.
        TrustedNotPossible = TRUSTED_NOT_POSSIBLE, FailedPrecondition, No;
        /// Payment in the scope of a trusted person.
        TrustedNeeded = TRUSTED_NEEDED, FailedPrecondition, No;
        /// `first_payment` is `off`.
        NewPayeesOff = NEW_PAYEES_OFF, FailedPrecondition, No;
        /// A looser choice before its time.
        LooseningWaits = LOOSENING_WAITS, FailedPrecondition, No;
        /// Submission without an answer.
        WarningNotAnswered = WARNING_NOT_ANSWERED, FailedPrecondition, No;
        /// Answer `goes_on` before `trust.warningPause`.
        WarningTooEarly = WARNING_TOO_EARLY, FailedPrecondition, No;
        /// Answer for another quote, warning or person.
        WarningNotForQuote = WARNING_NOT_FOR_QUOTE, FailedPrecondition, No;
        /// Movement of another person, or older than `trust.reportWindow`.
        ReportNotPossible = REPORT_NOT_POSSIBLE, FailedPrecondition, No;
        /// An open report names the payment.
        AlreadyReported = ALREADY_REPORTED, FailedPrecondition, No;
        /// Withdrawal while others report the same receiver.
        ReportInWork = REPORT_IN_WORK, FailedPrecondition, No;
        /// More than `trust.noticeMax` notices.
        NoticeLimit = NOTICE_LIMIT, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`TrustApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, TrustError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, TrustError>(bench, OPERATIONS, CASES, &[]).await
    }
}
