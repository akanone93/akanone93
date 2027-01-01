// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of the module in closing a customer (AGT-117).

use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, DbStore, EntityRef, Halt, NoError, Refusal};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::core::{code, read_id};
use crate::fault::{DAMAGED, Fault};
use crate::queries::{ForgetPreference, HeldWallets, LeaveAssisting, Obligations};
use crate::{AgentModule, Answer, Outside, Relation, Unanswered};

/// The one obligation that closing itself ends.
const ASSISTANT: &str = "leave_assistant";

impl<O: Outside> AgentModule<O> {
    /// Everything that must be settled before this person can leave. A balance that is not
    /// known to be zero counts as money that is left.
    ///
    /// # Errors
    /// Where an answer does not come.
    pub async fn obligations(&self, ctx: &mut Context, party: PartyId) -> Answer<Vec<Obligation>> {
        self.owed(ctx, party).await.map_err(|_| Unanswered)
    }

    async fn owed(&self, ctx: &mut Context, party: PartyId) -> Result<Vec<Obligation>, Fault> {
        let holder = party.to_string();
        let (rows, wallets) = ctx
            .read_boxed(|tx| {
                let holder = &holder;
                Box::pin(async move {
                    let rows = tx.all::<Obligations>((holder,)).await?;
                    Ok::<_, Fault>((rows, tx.all::<HeldWallets>((holder,)).await?))
                })
            })
            .await?;
        let entry = |kind, reference: Option<&str>, action| {
            let reference = reference
                .map(EntityRef::parse)
                .transpose()
                .map_err(|_| DAMAGED)?;
            Ok::<_, Fault>(Obligation {
                kind,
                reference,
                action: code(action)?,
            })
        };
        let mut all = Vec::new();
        for (what, reference) in rows {
            let (kind, action) = match what.as_str() {
                "contract" => (ObligationKind::Other, "end_contract"),
                "commission" => (ObligationKind::Balance, "await_commission"),
                "handover" => (ObligationKind::PendingPayment, "settle_handover"),
                "request" => (ObligationKind::PendingPayment, "end_request"),
                "assistant" => (ObligationKind::Other, ASSISTANT),
                _ => return Err(DAMAGED),
            };
            all.push(entry(kind, reference.as_deref(), action)?);
        }
        for (wallet,) in wallets {
            let balance = self.outside.balance(read_id(&wallet)?).await?;
            if balance.stale || balance.available_minor != 0 {
                let kind = ObligationKind::Balance;
                all.push(entry(kind, Some(&wallet), "empty_wallet")?);
            }
        }
        Ok(all)
    }

    /// At closing: ends the assistant relations and removes the preferences. Says no, and
    /// changes nothing, while anything else is open.
    ///
    /// # Errors
    /// Where an answer does not come; the closing is repeated.
    pub async fn close_party(&self, ctx: &mut Context, party: PartyId) -> Answer<bool> {
        self.leave(ctx, party).await.map_err(|_| Unanswered)
    }

    async fn leave(&self, ctx: &mut Context, party: PartyId) -> Result<bool, Fault> {
        let open = self.owed(ctx, party).await?;
        if open.iter().any(|o| o.action.as_str() != ASSISTANT) {
            return Ok(false);
        }
        let holder = party.to_string();
        for outlet in open.iter().filter_map(|o| o.reference.as_ref()) {
            self.boundaries.step_boundary(Boundary::new(
                "agent.Close",
                "relation",
                Moment::BeforeSending,
            ));
            self.outside
                .unrelate(Relation::AssistantOf, &holder, outlet.as_str())
                .await?;
        }
        self.boundaries
            .step_boundary(Boundary::new("agent.Close", "store", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Close"), |tx| {
            let holder = &holder;
            Box::pin(async move {
                tx.run::<LeaveAssisting>((holder,)).await?;
                tx.run::<ForgetPreference>((holder,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(true)
    }
}

impl<O: Outside> ClosureParticipant for AgentModule<O> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let obligations = self
            .owed(ctx, request.party_id)
            .await
            .map_err(|_| again())?;
        Ok(ListObligationsResponse { obligations })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        match self.leave(ctx, request.party_id).await {
            Ok(true) => Ok(CloseResponse {}),
            Ok(false) | Err(_) => Err(again().into()),
        }
    }
}

/// Nothing is ended yet, or nobody knows: who closes asks again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(60);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}
