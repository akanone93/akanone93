// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Accounts and Wallets View.
//!
//! Other modules see [`AccountApi`], its types and [`AccountError`]. The operations stand in
//! `docs/modules/accounts.md`.

mod choices;
mod fault;
pub mod forms;
mod history;
mod index;
mod interface;
mod linking;
mod links;
mod making;
mod module;
mod papers;
mod queries;
mod receipt;
mod seal;
mod sharing;
mod sheet;
mod sources;
mod statements;
mod store;
mod totals;
mod view;

pub use interface::*;
pub use linking::{Approvals, LinkApproval, LinkQuestion};
pub use links::NewLink;
pub use papers::*;
pub use seal::Keys;
pub use sharing::MiniLine;
pub use sources::*;
pub use view::AccountModule;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "accounts"
);

use kit_db::Migration;
use kit_errors::codes::accounts::Accounts as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        160,
        "0160_accounts",
        include_str!("../../../migrations/0160_accounts.sql"),
    ),
    Migration::new(
        161,
        "0161_accounts_entries",
        include_str!("../../../migrations/0161_accounts_entries.sql"),
    ),
    Migration::new(
        162,
        "0162_accounts_linking",
        include_str!("../../../migrations/0162_accounts_linking.sql"),
    ),
    Migration::new(
        163,
        "0163_accounts_papers",
        include_str!("../../../migrations/0163_accounts_papers.sql"),
    ),
    Migration::new(
        456,
        "0456_accounts_verify_address",
        include_str!("../../../migrations/0456_accounts_verify_address.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum AccountError(Codes) {
        /// No value can be read and none is known.
        SourceUnavailable = SOURCE_UNAVAILABLE, FailedPrecondition, No;
        /// Value older than the limit.
        BalanceTooOld = BALANCE_TOO_OLD, FailedPrecondition, No;
        /// Account not the customer's, unknown or closed.
        LinkNotPossible = LINK_NOT_POSSIBLE, FailedPrecondition, No;
        /// Blocked, dormant or closed.
        AccountLimited = ACCOUNT_LIMITED, FailedPrecondition, No;
        /// A viewer tries an owner action.
        RightTooLow = RIGHT_TOO_LOW, FailedPrecondition, No;
        /// Movement not completed.
        NoReceiptYet = NO_RECEIPT_YET, FailedPrecondition, No;
        /// Period too long or in the future.
        PeriodInvalid = PERIOD_INVALID, FailedPrecondition, No;
        /// Daily number reached.
        MiniStatementLimit = MINI_STATEMENT_LIMIT, FailedPrecondition, No;
        /// Production failed.
        DocumentFailed = DOCUMENT_FAILED, FailedPrecondition, No;
        /// Older period not yet ready.
        HistoryPreparing = HISTORY_PREPARING, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`AccountApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{AccountError, CASES, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, AccountError>(bench, OPERATIONS, CASES, &[]).await
    }
}
