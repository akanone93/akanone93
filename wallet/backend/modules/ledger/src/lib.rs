// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The record of money: accounts, balanced journals, holds and balances.
//!
//! Other modules see [`LedgerApi`], its types and [`LedgerError`]. Trait, types and the table
//! of operations are generated from `docs/modules/ledger.md` and `proto/wallet/v1/ledger.proto`.
//!
//! [`Ledger`] is the module: one function for each operation, below the interface. A function
//! that takes a [`kit_db::Tx`] joins the transaction of its caller. A refusal stores nothing.
//! What the rules of the ledger promise stands in the database, in the functions, constraints and
//! triggers of the migrations `0010` to `0018`; this crate asks for it and explains the answer.

mod accounts;
mod api;
mod chain;
mod chart;
mod days;
mod fault;
mod forms;
mod holds;
mod intent;
mod interface;
mod jobs;
mod lists;
mod module;
mod once;
mod page;
mod ports;
mod posting;
mod proof;
mod queries;
mod reading;
mod refusal;
mod seal;
mod settings;
mod source;
mod stored;
mod tell;
mod together;
mod values;

pub use chain::{ChainKey, ChainSignature, Pending, RootStatement, Unavailable, Watch};
pub use chart::{Chart, ChartEntry, CodeTaken};
pub use fault::Fault;
pub use holds::{HoldAndBalance, HoldEnding, HoldPlacement, StoredHold};
pub use intent::{Intent, ModuleName, NotAModule};
pub use interface::*;
pub use jobs::{Alarm, Duty};
pub use lists::LinePage;
pub use module::Ledger;
pub use ports::{Configuration, Outbox};
pub use seal::{SealDelay, SealReport};
pub use settings::{OutOfBounds, Settings};
pub use source::Source;
pub use stored::{StoredJournal, StoredLine};
pub use tell::{EventOutbox, Storage};
pub use together::{Change, ChangeResult};

use kit_db::Migration;
use kit_errors::codes::ledger::Ledger as Codes;
use kit_ids::LedgerAccountId;
use kit_money::Money;

macro_rules! migration {
    ($number:literal, $name:literal) => {
        Migration::new(
            $number,
            $name,
            include_str!(concat!("../../../migrations/", $name, ".sql")),
        )
    };
}

/// The migrations of the ledger, after those of the kit.
pub const MIGRATIONS: &[Migration] = &[
    migration!(10, "0010_ledger_accounts"),
    migration!(11, "0011_ledger_journals"),
    migration!(12, "0012_ledger_holds"),
    migration!(13, "0013_ledger_posting"),
    migration!(14, "0014_ledger_busy"),
    migration!(15, "0015_ledger_proofs"),
    migration!(16, "0016_ledger_days"),
    migration!(17, "0017_ledger_requests"),
    migration!(18, "0018_ledger_keeping"),
    migration!(19, "0019_ledger_storage"),
];

/// Every query of the ledger, for the test that compares them with the database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the ledger refuses. Nothing is stored when it does.
    pub enum LedgerError(Codes) {
        /// Debits and credits differ.
        JournalUnbalanced = JOURNAL_UNBALANCED, InvalidArgument, No;
        /// There is no such account.
        AccountNotFound = ACCOUNT_NOT_FOUND, NotFound, No;
        /// The side of the account is blocked.
        AccountBlocked { account_id: LedgerAccountId } = ACCOUNT_BLOCKED, FailedPrecondition, No;
        /// The available balance is too low.
        InsufficientFunds { account_id: LedgerAccountId, available: Money } = INSUFFICIENT_FUNDS, FailedPrecondition, NewIntention;
        /// The account is closed.
        AccountClosed { account_id: LedgerAccountId } = ACCOUNT_CLOSED, FailedPrecondition, No;
        /// The currency of a line is not that of its account.
        CurrencyMismatch = CURRENCY_MISMATCH, InvalidArgument, No;
        /// The hold is captured, released or expired.
        HoldNotActive = HOLD_NOT_ACTIVE, FailedPrecondition, No;
        /// More is to be used or given back than the hold still has.
        HoldExceeded = HOLD_EXCEEDED, FailedPrecondition, No;
        /// The business day of the journal is no longer open.
        DayClosed = DAY_CLOSED, FailedPrecondition, NewIntention;
        /// The journal is already reversed.
        AlreadyReversed = ALREADY_REVERSED, AlreadyExists, No;
        /// The account has a balance or an active hold.
        AccountNotEmpty = ACCOUNT_NOT_EMPTY, FailedPrecondition, NewIntention;
        /// The account code is not in the chart.
        UnknownAccountCode = UNKNOWN_ACCOUNT_CODE, InvalidArgument, No;
        /// The journal has more lines than allowed.
        TooManyLines = TOO_MANY_LINES, InvalidArgument, No;
    }
}

/// The checks that every implementation of [`LedgerApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, LedgerError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, LedgerError>(bench, OPERATIONS, CASES, &[]).await
    }
}
