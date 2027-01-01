// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module has tied to a wallet, for `wallets` before it closes one (`WAL-080`).

use core::time::Duration;

use kit_contract::shared::wallet_use::{ListUsesRequest, ListUsesResponse, Use, WalletUse, op};
use kit_contract::{Admitted, Code, DbStore, EntityRef, NoError, Refusal};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::queries::WalletUses;
use crate::{Outside, TransferModule};

/// Nobody knows now: the wallet stays open and is asked about again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(5);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}

fn one((kind, reference, next): (String, String, String)) -> Option<Use> {
    Some(Use {
        kind: Code::parse(&kind).ok()?,
        reference: EntityRef::parse(&reference).ok()?,
        next_step: Code::parse(&next).ok()?,
    })
}

impl<O: Outside> WalletUse for TransferModule<O> {
    type Store = DbStore;

    async fn list_uses(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListUses>,
        request: ListUsesRequest,
    ) -> Result<ListUsesResponse, Refusal<NoError>> {
        let wallet = request.wallet_id.to_string();
        let found = ctx.read_boxed(|rx| {
            let wallet = &wallet;
            Box::pin(async move { rx.all::<WalletUses>((wallet,)).await })
        });
        let found = found.await.map_err(|_| again())?;
        let uses = found.into_iter().map(one).collect::<Option<_>>();
        Ok(ListUsesResponse {
            uses: uses.ok_or_else(again)?,
        })
    }
}
