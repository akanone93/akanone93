// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets of every kind: owners, holders, restrictions, balances, kept money and the proof
//! that the money of customers is covered.
//!
//! Other modules see [`WalletApi`], its types and [`WalletError`]. Trait, types and the table
//! of operations are generated from `docs/modules/wallets.md` and
//! `proto/wallet/v1/wallets.proto`.

mod api;
mod both;
mod connected;
mod dormancy;
mod endings;
mod estates;
mod facts;
mod interface;
mod leaving;
mod levels;
mod mode;
mod module;
mod money;
mod moved;
mod native;
mod news;
mod number;
mod opening;
mod owed;
mod pack;
pub mod provider;
mod queries;
mod replacement;
mod restrictions;
mod safeguarding;
mod statements;
mod stops;
mod tell;
mod unclaimed;
mod unclaimed_rows;

pub use api::NativeWallets;
pub use both::BothAmounts;
pub use connected::{
    BankSystem, Connected, ConnectedAccounts, ConnectedReversal, ConnectedTransfer, Enquiry,
    ExitInstruction, ExitPermit, MovementOwner, Progress, Prolonged, ProviderView, RemoteAnswer,
    RemoteBalance, RemoteChange, RemoteLine, Reply, StatedHold, WalletExit,
};
pub use dormancy::Identities;
pub use endings::{Ties, Uses};
pub use facts::CustomerFacts;
pub use interface::*;
pub use levels::{CellLevel, Levels};
pub use mode::{ModalProvider, WalletMode};
pub use module::{Counting, Fault, HandOver, Outbox, Settings, Wallets};
pub use money::{Balance, Line, Place};
pub use native::NativeProvider;
pub use news::Parties;
pub use number::is_wallet_number;
pub use opening::{Evidence, HolderChange, Opened, Opening, Proposed};
pub use owed::Spendable;
pub use pack::{PackFile, PackLists, PackSink};
pub use replacement::{CarryOver, Replacement, ReplacementProof, Rounding};
pub use restrictions::{Restriction, TwoStaff};
pub use safeguarding::{Alarm, BankBalance, BankBalances, BankShare, Banks};
pub use stops::{About, Stops};
pub use tell::{EventOutbox, Storage};
pub use unclaimed::{Booked, OtherClaim};

use kit_db::Migration;

macro_rules! migration {
    ($number:literal, $name:literal) => {
        Migration::new(
            $number,
            $name,
            include_str!(concat!("../../../migrations/", $name, ".sql")),
        )
    };
}

/// The migrations of the module; those of the ledger come before.
pub const MIGRATIONS: &[Migration] = &[
    migration!(60, "0060_wallet"),
    migration!(61, "0061_wallet_functions"),
    migration!(62, "0062_wallet_requests"),
    migration!(63, "0063_wallet_changes"),
    migration!(64, "0064_wallet_endings"),
    migration!(65, "0065_wallet_dormancy"),
    migration!(66, "0066_wallet_statements"),
    migration!(67, "0067_wallet_safeguarding"),
    migration!(68, "0068_wallet_unclaimed"),
    migration!(69, "0069_wallet_estates"),
    migration!(417, "0417_wallet_connected"),
    migration!(418, "0418_wallet_both_currencies"),
    migration!(457, "0457_wallet_holder_votes"),
    migration!(466, "0466_wallet_pack"),
    migration!(506, "0506_wallet_pots"),
    migration!(523, "0523_wallet_sweeps"),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The queries of connected mode.
pub const CONNECTED_QUERIES: &[kit_db::Checked] = queries::CONNECTED;

/// The queries of both currencies.
pub const BOTH_QUERIES: &[kit_db::Checked] = queries::BOTH;

use kit_contract::Code;
use kit_errors::codes::wallets::Wallets as Codes;
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The samples with which the wallets pass the suite of a participant of a closure.
pub const CLOSURE_CASES: &str = include_str!("../closure.json");

kit_contract::module_errors! {
    /// Why the wallets refuse. Nothing is stored when they do.
    pub enum WalletError(Codes) passes ledger::LedgerError {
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

    /// Codes that no operation of the table gives: those of a hold or posting, whose samples
    /// stand in `provider.json`, and that of the watch, which no operation can cause.
    const ELSEWHERE: &[Wallets] = &[
        Wallets::WALLET_RESTRICTED,
        Wallets::WALLET_DORMANT,
        Wallets::WALLET_PENDING,
        Wallets::MINIMUM_BALANCE,
        Wallets::HOLD_NOT_PROVEN,
        Wallets::OWNER_FIXED,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| code.code()).collect();
        run_all::<_, WalletError>(bench, OPERATIONS, CASES, &elsewhere).await
    }

    #[cfg(test)]
    mod tests {
        use super::{ELSEWHERE, Wallets};
        use crate::provider::suite::OWN;

        // Verifies: DLV-004.
        #[test]
        fn every_code_that_the_table_leaves_out_has_a_sample_with_the_provider() {
            let left: Vec<_> = ELSEWHERE
                .iter()
                .filter(|code| !OWN.contains(code))
                .collect();
            assert_eq!(left, [&Wallets::OWNER_FIXED]);
        }
    }
}
