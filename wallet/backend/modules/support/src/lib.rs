// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Help, Complaints and Disputes.
//!
//! Other modules see [`SupportApi`], its types and [`SupportError`]. The operations stand in
//! `docs/modules/support.md`.

mod abilities;
mod abilities_money;
mod assistant;
mod base;
mod calls;
mod case_view;
mod cases;
mod compensation;
mod complaint;
mod content;
mod convo;
mod dates;
mod decide;
mod desk;
mod dispute;
mod dispute_money;
mod dispute_ports;
mod dispute_row;
mod dispute_sweep;
mod editors;
mod fault;
mod help;
mod hidden;
mod hours;
mod interface;
mod module;
mod once;
mod own;
mod ports;
mod queries;
mod received_claim;
mod receiver_claim;
mod records;
mod seal;
mod search;
mod secrets;
mod staff;
mod state;
mod sweeps;
mod system;
mod tell;
mod tricked;
mod upload;
mod view;
mod watch;

pub use assistant::{AssistantAnswer, AssistantQuestion, Assisted, Confidence, Source};
pub use compensation::{Adjustment, AdjustmentAnswer, Compensation};
pub use desk::DeskUpdate;
pub use dispute_ports::{
    Act, ArrivedMovement, ClaimPayment, DisputeNotice, DisputePorts, DisputeSettings,
    DisputedMovement, Evidence, KindRule, OtherSideQuestion, Protection, Remedy, RemedyAnswer,
    ShareClaim, SystemMovement, TrickedRule,
};
pub use editors::{Closed, HelpReport, check_articles};
pub use fault::SweepFailed;
pub use interface::*;
pub use module::SupportModule;
pub use own::ReportRow;
pub use ports::{
    About, Alert, AnswerDocument, Article, Calendar, CallbackWanted, Deadline, DeskMessage,
    Finding, Ports, Settings, StaffView, Team, Unjoined, Verdict,
};
pub use records::ExpiredCase;
pub use seal::Keys;
pub use secrets::SecretWords;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "support"
);

use kit_contract::Token;
use kit_db::Migration;
use kit_errors::codes::support::Support as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        270,
        "0270_support",
        include_str!("../../../migrations/0270_support.sql"),
    ),
    Migration::new(
        271,
        "0271_support_assistant",
        include_str!("../../../migrations/0271_support_assistant.sql"),
    ),
    Migration::new(
        272,
        "0272_support_calls",
        include_str!("../../../migrations/0272_support_calls.sql"),
    ),
    Migration::new(
        273,
        "0273_support_state",
        include_str!("../../../migrations/0273_support_state.sql"),
    ),
    Migration::new(
        274,
        "0274_support_complaint",
        include_str!("../../../migrations/0274_support_complaint.sql"),
    ),
    Migration::new(
        275,
        "0275_support_compensation",
        include_str!("../../../migrations/0275_support_compensation.sql"),
    ),
    Migration::new(
        276,
        "0276_support_records",
        include_str!("../../../migrations/0276_support_records.sql"),
    ),
    Migration::new(
        277,
        "0277_support_dispute",
        include_str!("../../../migrations/0277_support_dispute.sql"),
    ),
    Migration::new(
        278,
        "0278_support_dispute_records",
        include_str!("../../../migrations/0278_support_dispute_records.sql"),
    ),
    Migration::new(
        393,
        "0393_support_code_block",
        include_str!("../../../migrations/0393_support_code_block.sql"),
    ),
    Migration::new(
        394,
        "0394_support_take_back",
        include_str!("../../../migrations/0394_support_take_back.sql"),
    ),
    Migration::new(
        396,
        "0396_support_satisfaction",
        include_str!("../../../migrations/0396_support_satisfaction.sql"),
    ),
    Migration::new(
        397,
        "0397_support_abilities",
        include_str!("../../../migrations/0397_support_abilities.sql"),
    ),
    Migration::new(
        460,
        "0460_support_tricked",
        include_str!("../../../migrations/0460_support_tricked.sql"),
    ),
    Migration::new(
        520,
        "0520_receiver_claims",
        include_str!("../../../migrations/0520_receiver_claims.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum SupportError(Codes) {
        /// Limit of open conversations.
        TooManyConversations = TOO_MANY_CONVERSATIONS, FailedPrecondition, No;
        /// Size, length, type or number.
        FileNotAccepted = FILE_NOT_ACCEPTED, InvalidArgument, No;
        /// A PIN, code, card or account number in a note or template.
        SecretInText = SECRET_IN_TEXT, InvalidArgument, No;
        /// The scan rejected a file.
        FileUnsafe = FILE_UNSAFE, InvalidArgument, No;
        /// Wrong, used or expired.
        CallCodeInvalid = CALL_CODE_INVALID, InvalidArgument, No;
        /// Answered too late.
        ConfirmationExpired = CONFIRMATION_EXPIRED, FailedPrecondition, No;
        /// Call back asked outside opening hours.
        OutsideHours = OUTSIDE_HOURS, FailedPrecondition, No;
        /// Same movement and category.
        ComplaintAlreadyOpen { number: Token } = COMPLAINT_ALREADY_OPEN, AlreadyExists, No;
        /// Reason or root cause missing.
        AnswerIncomplete = ANSWER_INCOMPLETE, InvalidArgument, No;
        /// After the window.
        ReopenTooLate = REOPEN_TOO_LATE, FailedPrecondition, No;
        /// Assignment to the person complained about or the team.
        HandlerExcluded = HANDLER_EXCLUDED, PermissionDenied, No;
        /// Kind does not fit the movement.
        KindNotApplicable = KIND_NOT_APPLICABLE, InvalidArgument, No;
        /// An open dispute exists.
        DisputeAlreadyOpen = DISPUTE_ALREADY_OPEN, AlreadyExists, No;
        /// Older than the window.
        DisputeTooLate = DISPUTE_TOO_LATE, FailedPrecondition, No;
        /// Movement still pending.
        OutcomeStillUnknown = OUTCOME_STILL_UNKNOWN, FailedPrecondition, No;
        /// Late or second appeal.
        AppealNotPossible = APPEAL_NOT_POSSIBLE, FailedPrecondition, No;
        /// A language is missing.
        NoticeTextMissing = NOTICE_TEXT_MISSING, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`SupportApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, SupportError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, SupportError>(bench, OPERATIONS, CASES, &[]).await
    }
}
