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
        JournalUnbalanced = JOURNAL_UNBALANCED;
        /// There is no such account.
        AccountNotFound = ACCOUNT_NOT_FOUND;
        /// The side of the account is blocked.
        AccountBlocked { account_id: LedgerAccountId } = ACCOUNT_BLOCKED;
        /// The available balance is too low.
        InsufficientFunds { account_id: LedgerAccountId, available: Money } = INSUFFICIENT_FUNDS;
        /// The account is closed.
        AccountClosed { account_id: LedgerAccountId } = ACCOUNT_CLOSED;
        /// The currency of a line is not that of its account.
        CurrencyMismatch = CURRENCY_MISMATCH;
        /// The hold is captured, released or expired.
        HoldNotActive = HOLD_NOT_ACTIVE;
        /// More is to be used or given back than the hold still has.
        HoldExceeded = HOLD_EXCEEDED;
        /// The business day of the journal is no longer open.
        DayClosed = DAY_CLOSED;
        /// The journal is already reversed.
        AlreadyReversed = ALREADY_REVERSED;
        /// The account has a balance or an active hold.
        AccountNotEmpty = ACCOUNT_NOT_EMPTY;
        /// The account code is not in the chart.
        UnknownAccountCode = UNKNOWN_ACCOUNT_CODE;
        /// The journal has more lines than allowed.
        TooManyLines = TOO_MANY_LINES;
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
