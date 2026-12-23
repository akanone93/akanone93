// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets of every kind: owners, holders, restrictions, balances, kept money and the proof
//! that the money of customers is covered.
//!
//! Other modules see [`WalletApi`], its types and [`WalletError`]. Trait, types and the table
//! of operations are generated from `docs/modules/wallets.md` and
//! `proto/wallet/v1/wallets.proto`.

mod interface;

pub use interface::*;

use kit_contract::Code;
use kit_errors::codes::wallets::Wallets;
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the wallets refuse. Nothing is stored when they do.
    pub enum WalletError(Wallets) passes ledger::LedgerError {
        /// The party has as many wallets as it may have.
        WalletLimitReached = WALLET_LIMIT_REACHED, FailedPrecondition, No;
        /// The side is blocked. The class is what the customer may know.
        WalletRestricted { reason_class: Code } = WALLET_RESTRICTED, FailedPrecondition, No;
        /// Money is to leave a dormant wallet.
        WalletDormant = WALLET_DORMANT, FailedPrecondition, NewIntention, "wallet.Reactivate";
        /// The wallet is not open yet.
        WalletPending { missing: Vec<Code> } = WALLET_PENDING, FailedPrecondition, NewIntention;
        /// Less than the smallest balance would be left.
        MinimumBalance { available: Money } = MINIMUM_BALANCE, FailedPrecondition, NewIntention;
        /// Evidence, owner, kind or currency do not allow the opening.
        OpeningRefused { reason: Code } = OPENING_REFUSED, FailedPrecondition, No;
        /// Another source has set the restriction, or a signature is missing.
        RestrictionOfOtherSource = RESTRICTION_OF_OTHER_SOURCE, PermissionDenied, No;
        /// The owner of a wallet never changes.
        OwnerFixed = OWNER_FIXED, FailedPrecondition, No;
        /// A holder has not confirmed.
        HolderApprovalMissing = HOLDER_APPROVAL_MISSING, FailedPrecondition, NewIntention;
        /// The provider gave no fitting statement about the hold.
        HoldNotProven = HOLD_NOT_PROVEN, FailedPrecondition, NewIntention;
        /// Somebody else claims without proof.
        ClaimNotProven { documents: Vec<Code> } = CLAIM_NOT_PROVEN, FailedPrecondition, NewIntention;
        /// Something must be settled before the wallet can be closed.
        WalletInUse { obstacles: Vec<WalletObstacle> } = WALLET_IN_USE, FailedPrecondition, NewIntention;
        /// Shares or documents of an estate are not complete.
        SharesInvalid = SHARES_INVALID, FailedPrecondition, NewIntention;
        /// The statement comes from the wrong source, or one before it is missing.
        StatementRefused = STATEMENT_REFUSED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`WalletApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::wallets::Wallets;

    use crate::{CASES, OPERATIONS, WalletError};

    /// Codes that holds, postings and the watch give, and no operation of the table.
    const ELSEWHERE: &[Wallets] = &[
        Wallets::WALLET_RESTRICTED,
        Wallets::WALLET_DORMANT,
        Wallets::WALLET_PENDING,
        Wallets::MINIMUM_BALANCE,
        Wallets::OWNER_FIXED,
        Wallets::HOLD_NOT_PROVEN,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| code.code()).collect();
        run_all::<_, WalletError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
