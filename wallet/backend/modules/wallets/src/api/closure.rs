// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The wallets as a `ClosureParticipant`. Who may call is declared with the interface.

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op,
};
use kit_contract::{Admitted, DbStore, Halt, NoError, Refusal};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};

use super::{NativeWallets, halted};
use crate::native::once::stop;

fn passed(refusal: Refusal<crate::WalletError>) -> Refusal<NoError> {
    Refusal::Passed(refusal.pass())
}

impl ClosureParticipant for NativeWallets {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let wallets = &self.wallets;
        let party = request.party_id;
        let ties = wallets.ties_of(ctx, party).await;
        let ties = &ties.map_err(|fault| passed(crate::native::refusal(stop(fault))))?;
        let cause = Cause::operation("wallet.ListObligations");
        let boundary = Boundary::new("wallet.ListObligations", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { wallets.obligations(tx, party, ties).await.map_err(stop) })
        });
        let obligations = done.await.map_err(crate::native::refusal);
        Ok(ListObligationsResponse {
            obligations: obligations.map_err(passed)?,
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let wallets = &self.wallets;
        let party = request.party_id;
        let ties = wallets.ties_of(ctx, party).await;
        let ties = &ties.map_err(|fault| passed(crate::native::refusal(stop(fault))))?;
        let cause = Cause::operation("wallet.CloseAll");
        let boundary = Boundary::new("wallet.Close", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { wallets.close_all(tx, party, ties).await.map_err(stop) })
        });
        match done.await.map_err(|stopped| halted(stopped, None)) {
            Ok(_) => Ok(CloseResponse {}),
            Err(Halt::Module(error)) => Err(Halt::Passed(kit_contract::Refused::of(error))),
            Err(Halt::Passed(refused)) => Err(Halt::Passed(refused)),
            Err(Halt::Unknown(unresolved)) => Err(Halt::Unknown(unresolved)),
        }
    }
}
