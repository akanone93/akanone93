// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as a `ClosureParticipant` (TRF-082).

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, DbStore, EntityRef, Halt, NoError, Refusal};
use kit_db::{Cause, Context};

use crate::fault::Fault;
use crate::module::TransferModule;
use crate::ports::Outside;
use crate::queries::{CloseParty, Obligations};
use crate::records::code;
use kit_flow::{Boundary, Moment};

fn obligation(row: &serde_json::Value) -> Result<Obligation, Fault> {
    let text = |name: &str| row.get(name).and_then(serde_json::Value::as_str);
    let movement = text("movement").ok_or(Fault::Damaged("movement"))?;
    let reference = EntityRef::parse(movement).map_err(|_| Fault::Damaged("movement"))?;
    Ok(Obligation {
        kind: ObligationKind::PendingPayment,
        reference: Some(reference),
        action: code(text("action").ok_or(Fault::Damaged("action"))?)?,
    })
}

impl<O: Outside> TransferModule<O> {
    async fn obligations_of(
        &self,
        ctx: &mut Context,
        party: &str,
    ) -> Result<ListObligationsResponse, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Obligations>((party,))))
            .await?;
        let (found,) = row.ok_or(Fault::Damaged("obligations"))?;
        let found: Vec<serde_json::Value> =
            serde_json::from_str(&found).map_err(|_| Fault::Damaged("obligations"))?;
        Ok(ListObligationsResponse {
            obligations: found.iter().map(obligation).collect::<Result<_, _>>()?,
        })
    }

    async fn close_of(&self, ctx: &mut Context, request: &CloseRequest) -> Result<(), Fault> {
        let (party, closure) = (request.party_id.to_string(), request.closure_id.to_string());
        let (party, closure) = (party.as_str(), closure.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.Close",
            "close_of",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.Close"), |tx| {
            Box::pin(async move {
                tx.optional::<CloseParty>((party, closure)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

impl<O: Outside> ClosureParticipant for TransferModule<O> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let party = request.party_id.to_string();
        let found = self.obligations_of(ctx, &party).await;
        found.map_err(|fault| refused(&fault))
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let done = self.close_of(ctx, &request).await;
        done.map_err(|fault| refused(&fault))?;
        Ok(CloseResponse {})
    }
}

/// Only general refusals can come out of closing.
fn refused(fault: &Fault) -> Refusal<NoError> {
    match fault {
        Fault::General(error) => Refusal::from(*error),
        _ => Refusal::from(kit_errors::GeneralError::DependencyUnavailable {
            after: core::time::Duration::from_secs(5),
        }),
    }
}
