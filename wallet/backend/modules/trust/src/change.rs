// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A change that a person confirmed: the confirmation is over exactly this request and is used
//! once.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::lift::confirmed;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{ChangeContent, Ports};
use crate::queries::{NoteProof, UseApproval};

/// The confirmation as it is stored.
pub(crate) struct Given {
    pub(crate) approval: RowId,
    pub(crate) content: String,
    pub(crate) request: String,
    pub(crate) device: Option<RowId>,
    pub(crate) session: RowId,
}

/// Uses the confirmation; a second use is as if there were none.
pub(crate) async fn spend(tx: &mut Tx<'_>, given: &Given, purpose: &str) -> Result<(), Fault> {
    if tx.run::<UseApproval>((given.approval, purpose)).await? != 1 {
        return Err(Fault::General(GeneralError::ApprovalRequired));
    }
    Ok(())
}

/// Keeps the confirmation of a looser choice, to be handed on.
pub(crate) async fn keep_proof(
    tx: &mut Tx<'_>,
    party: RowId,
    kind: &str,
    given: &Given,
) -> Result<i64, Fault> {
    let params = (
        party,
        kind,
        given.approval,
        &*given.content,
        &*given.request,
        given.device,
        given.session,
    );
    let (id,) = tx
        .optional::<NoteProof>(params)
        .await?
        .ok_or(Fault::Damaged("proof"))?;
    Ok(id)
}

impl<P: Ports> TrustModule<P> {
    /// The confirmation of the person over exactly this request; no answer is no yes.
    pub(crate) async fn confirmation<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Given, Fault> {
        let principal = admitted.principal();
        let (session, person, approved) = confirmed(principal)?;
        let written = request.write().to_string();
        let ask = ChangeContent {
            approval: approved.id(),
            content: approved.content().to_string(),
            person,
            operation: O::OPERATION.full_name,
            request: written.clone(),
        };
        match self.ask(self.ports.confirms_change(&ask)).await {
            Some(true) => Ok(Given {
                approval: row(approved.id().to_bytes()),
                content: ask.content,
                request: written,
                device: principal.device().map(|d| row(d.id.to_bytes())),
                session: row(session.to_bytes()),
            }),
            Some(false) => Err(Fault::General(GeneralError::ApprovalRequired)),
            None => Err(Fault::unanswered()),
        }
    }

    /// `TRS-019`: whether the phone of the request may remove a protection of this party.
    pub(crate) async fn may_loosen<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        party: PartyId,
    ) -> Result<(), Fault> {
        let principal = admitted.principal();
        let person = principal.party().ok_or_else(Fault::not_found)?;
        let stop = self.protection(ctx, party).await?;
        let stopped = stop.and_then(|stop| stop.stopped_at);
        let device = principal.device().map(|d| d.id);
        self.phone_stands(person, device, stopped).await
    }

    /// The first answer of the key of this change, taken before anything else is looked at.
    pub(crate) async fn keyed<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &O::Request,
        party: PartyId,
    ) -> Result<(Once, Option<O::Answer>), Fault> {
        let once = Once::of(&self.keys, admitted, request, &party.to_string())?;
        let first = self.claim(ctx, &once, O::OPERATION.full_name).await?;
        Ok((once, first))
    }

    /// Frees the key of a change that was refused.
    pub(crate) async fn free_refused<A>(
        &self,
        ctx: &mut Context,
        once: &Once,
        operation: &'static str,
        done: Result<A, Fault>,
    ) -> Result<A, Fault> {
        if done.is_err() {
            self.boundaries.step_boundary(Boundary::new(
                "trust.change",
                "free_refused 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(operation), |tx| {
                Box::pin(async move { once.release(tx).await })
            })
            .await?;
        }
        done
    }
}
