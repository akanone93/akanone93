// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module has tied to a wallet, for `wallets` before it closes one (`WAL-080`).

use core::time::Duration;

use kit_contract::shared::wallet_use::{ListUsesRequest, ListUsesResponse, Use, WalletUse, op};
use kit_contract::{Admitted, Code, DbStore, EntityRef, NoError, Refusal};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{SavingsGroupId, SavingsId};

use crate::common::{id, rid};
use crate::fault::Fault;
use crate::queries::WalletUses;
use crate::{Outside, SavingsModule};

/// Nobody knows now: the wallet stays open and is asked about again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(5);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}

fn one((kind, row, next): (String, String, String)) -> Result<Use, Fault> {
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged);
    let reference = if kind == "group" {
        id!(SavingsGroupId, &row)?.to_string()
    } else {
        id!(SavingsId, &row)?.to_string()
    };
    Ok(Use {
        kind: code(&kind)?,
        reference: EntityRef::parse(&reference).map_err(|_| Fault::Damaged)?,
        next_step: code(&next)?,
    })
}

impl<O: Outside> WalletUse for SavingsModule<O> {
    type Store = DbStore;

    async fn list_uses(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListUses>,
        request: ListUsesRequest,
    ) -> Result<ListUsesResponse, Refusal<NoError>> {
        let wallet = rid!(request.wallet_id);
        let found =
            ctx.read_boxed(|rx| Box::pin(async move { rx.all::<WalletUses>((wallet,)).await }));
        let found = found.await.map_err(|_| again())?;
        let uses = found.into_iter().map(one).collect::<Result<_, _>>();
        Ok(ListUsesResponse {
            uses: uses.map_err(|_| again())?,
        })
    }
}
