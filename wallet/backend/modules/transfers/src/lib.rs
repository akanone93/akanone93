// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers.
//!
//! Other modules see [`TransferApi`], its types and [`TransferError`]. The operations stand in
//! `docs/modules/transfers.md`.

mod abroad;
mod abroad_ports;
mod acting;
mod answers;
mod check;
mod claims;
mod closing;
mod fault;
mod interface;
mod load;
mod module;
mod network_recalls;
mod network_requests;
mod news;
mod once;
mod outlet;
mod party_data;
mod payee;
mod ports;
mod prepare;
mod queries;
mod quoted;
mod recalls;
mod receiver;
mod records;
mod remit_returns;
mod requests;
mod returns;
mod row;
mod run;
mod run_ports;
mod schedule;
mod schedule_manage;
mod schedule_target;
mod splits;
mod uses;

pub use abroad_ports::*;
pub use acting::{Acting, Wish};
pub use claims::ClaimOffer;
pub use interface::*;
pub use module::TransferModule;
pub use network_requests::NetworkRequest;
pub use party_data::PartyData;
pub use payee::Refusal as TransferRefusal;
pub use ports::*;
pub use run_ports::*;

use kit_contract::Names;
use kit_db::Migration;
use kit_errors::codes::transfers::Transfers as Codes;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "transfer"
);
kit_events::published!(TransferEvent: source = "transfers", module = Storage, subscribers = [
    "risk" => ["transfer.payeeAdded.v1"],
    "messages" => [
        "transfer.payeeAdded.v1",
        "transfer.requestReceived.v1",
        "transfer.requestAnswered.v1",
        "transfer.scheduleFailed.v1",
        "transfer.schedulePaused.v1",
        "transfer.recallChanged.v1",
    ],
]);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        200,
        "0200_transfers",
        include_str!("../../../migrations/0200_transfers.sql"),
    ),
    Migration::new(
        201,
        "0201_transfers_schedules",
        include_str!("../../../migrations/0201_transfers_schedules.sql"),
    ),
    Migration::new(
        202,
        "0202_transfers_requests",
        include_str!("../../../migrations/0202_transfers_requests.sql"),
    ),
    Migration::new(
        203,
        "0203_transfers_recalls",
        include_str!("../../../migrations/0203_transfers_recalls.sql"),
    ),
    Migration::new(
        204,
        "0204_transfers_claims",
        include_str!("../../../migrations/0204_transfers_claims.sql"),
    ),
    Migration::new(
        205,
        "0205_transfers_abroad",
        include_str!("../../../migrations/0205_transfers_abroad.sql"),
    ),
    Migration::new(
        206,
        "0206_transfers_closing",
        include_str!("../../../migrations/0206_transfers_closing.sql"),
    ),
    Migration::new(
        207,
        "0207_transfers_returns",
        include_str!("../../../migrations/0207_transfers_returns.sql"),
    ),
    Migration::new(
        208,
        "0208_transfers_network",
        include_str!("../../../migrations/0208_transfers_network.sql"),
    ),
    Migration::new(
        209,
        "0209_transfers_network_recalls",
        include_str!("../../../migrations/0209_transfers_network_recalls.sql"),
    ),
    Migration::new(
        524,
        "0524_transfers_stops",
        include_str!("../../../migrations/0524_transfers_stops.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum TransferError(Codes) {
        /// Unknown, hidden or blocking receiver.
        ReceiverNotReachable { ways: Names } = receiver_not_reachable(ways), FailedPrecondition, No;
        /// Check digits or bank wrong.
        AccountNumberInvalid = ACCOUNT_NUMBER_INVALID, FailedPrecondition, No;
        /// Look-up limit reached.
        TooManyLookups = TOO_MANY_LOOKUPS, FailedPrecondition, No;
        /// QR code of another kind or with a web address.
        CodeNotSupported = CODE_NOT_SUPPORTED, FailedPrecondition, No;
        /// Close match or no match not confirmed.
        NameConfirmationNeeded = NAME_CONFIRMATION_NEEDED, FailedPrecondition, No;
        /// Time-out with setting `stop`.
        NameCheckUnavailable = NAME_CHECK_UNAVAILABLE, FailedPrecondition, No;
        /// Removed or blocked.
        PayeeNotUsable = PAYEE_NOT_USABLE, FailedPrecondition, No;
        /// Claimed, returned or cancelled already.
        ClaimNotOpen = CLAIM_NOT_OPEN, FailedPrecondition, No;
        /// The customer has switched instant payments off.
        InstantSwitchedOff = INSTANT_SWITCHED_OFF, FailedPrecondition, No;
        /// Closed or switched off.
        CorridorNotAvailable = CORRIDOR_NOT_AVAILABLE, FailedPrecondition, No;
        /// Required data absent.
        SenderReceiverDataMissing { missing: Names } =
            sender_receiver_data_missing(missing), FailedPrecondition, No;
        /// Cancel after payment.
        AlreadyPaidOut = ALREADY_PAID_OUT, FailedPrecondition, No;
        /// Missing approval or outside it.
        ScheduleApprovalNeeded = SCHEDULE_APPROVAL_NEEDED, FailedPrecondition, No;
        /// Cancel after submission.
        RunAlreadySent = RUN_ALREADY_SENT, FailedPrecondition, No;
        /// Past date, bad rule or end before start.
        ScheduleInvalid = SCHEDULE_INVALID, FailedPrecondition, No;
        /// Final request.
        RequestNotOpen = REQUEST_NOT_OPEN, FailedPrecondition, No;
        /// Payment in preparation or running.
        RequestBeingPaid = REQUEST_BEING_PAID, FailedPrecondition, No;
        /// Too many requests.
        RequestLimit = REQUEST_LIMIT, FailedPrecondition, No;
        /// Reminder too soon or too many.
        ReminderLimit = REMINDER_LIMIT, FailedPrecondition, No;
        /// People or sum wrong.
        SplitInvalid = SPLIT_INVALID, FailedPrecondition, No;
        /// More than received.
        ReturnExceedsReceived = RETURN_EXCEEDS_RECEIVED, FailedPrecondition, No;
        /// Too late, not completed or already open.
        RecallNotPossible = RECALL_NOT_POSSIBLE, FailedPrecondition, No;
        /// More than 140 characters.
        NoteTooLong = NOTE_TOO_LONG, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`TransferApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::ContractError;
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, TransferError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, TransferError>(bench, OPERATIONS, CASES, &[]).await
    }

    /// The checks of the named operations only, for an implementation that has built no
    /// other; `elsewhere` are the last digits of the errors that only the others give.
    pub async fn run_only(bench: &impl Bench, built: &[&str], elsewhere: &[&str]) -> Vec<String> {
        let elsewhere: Vec<_> = <TransferError as ContractError>::codes()
            .into_iter()
            .filter(|code| elsewhere.iter().any(|end| code.to_string().ends_with(end)))
            .collect();
        let table: Vec<_> = OPERATIONS
            .iter()
            .filter(|o| built.contains(&o.name))
            .copied()
            .collect();
        let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap_or_default();
        let cases: Vec<_> = cases
            .into_iter()
            .filter(|case| {
                case["operation"]
                    .as_str()
                    .is_some_and(|name| built.contains(&name))
            })
            .collect();
        let cases = serde_json::Value::Array(cases).to_string();
        run_all::<_, TransferError>(bench, table.leak(), &cases, &elsewhere).await
    }
}
