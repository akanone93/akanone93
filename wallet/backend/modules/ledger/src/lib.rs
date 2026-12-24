// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The record of money: accounts, balanced journals, holds and balances.
//!
//! Other modules see [`LedgerApi`], its types and [`LedgerError`]. Trait, types and the table
//! of operations are generated from `docs/modules/ledger.md` and `proto/wallet/v1/ledger.proto`.

mod interface;

pub use interface::*;

use kit_errors::codes::ledger::Ledger;
use kit_ids::LedgerAccountId;
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the ledger refuses. Nothing is stored when it does.
    pub enum LedgerError(Ledger) {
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
