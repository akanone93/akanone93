// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module has tied to a wallet (wallets.md §4.5, `WAL-080`).

use kit_ids::WalletId;

use super::operation;
use crate::{Access, Approval, Code, EntityRef, Module, NoError, Operation};

const ACCESS: &[Access] = &[Access::modules(&[Module::Wallets], &[Approval::None])];
const LIST: Operation = operation("ListUses", "WalletUse.ListUses", ACCESS);

crate::message! {
    /// One thing that would lose its wallet.
    pub struct Use {
        /// What it is, for example a card or a savings rule.
        kind: Code,
        /// The thing itself.
        reference: EntityRef,
        /// What frees the wallet.
        next_step: Code,
    }

    /// Request of `ListUses`.
    pub struct ListUsesRequest {
        /// The wallet.
        wallet_id: WalletId,
    }

    /// Answer of `ListUses`.
    pub struct ListUsesResponse {
        /// Every use; empty if there is none.
        uses: Vec<Use>,
    }
}

crate::interface! {
    /// A module that ties something to wallets. `wallets` asks it before it closes one.
    pub trait WalletUse, WalletUseDoor, NoError {
        /// Everything that the module has tied to a wallet.
        reads ListUses(LIST) fn list_uses(ListUsesRequest) -> ListUsesResponse;
    }
}

/// Samples for the fake: a wallet that is used, and one that is not.
pub const CASES: &str = include_str!("wallet_use.json");

#[cfg(feature = "fake")]
crate::fake! {
    /// Answers for a module that ties something to wallets.
    pub struct WalletUseFake for crate::shared::wallet_use: WalletUse(NoError);
        reads ListUses fn list_uses(ListUsesRequest) -> ListUsesResponse;
}

/// The checks that every implementation passes with the samples of its own module, fake or real.
/// The samples show each kind of use that the document of the module names.
#[cfg(feature = "suite")]
pub async fn suite(bench: &impl crate::suite::Bench, cases: &str) -> Vec<String> {
    crate::suite::run::<_, NoError>(bench, OPERATIONS, cases, &[]).await
}
