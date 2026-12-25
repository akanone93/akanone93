// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keeping and ending the records of complaints (SUP-086, SUP-087): what `consent` may delete,
//! what an open case holds, and the part of the module in the closure of a customer.

use kit_contract::shared::closure::{
    self, CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind,
};
use kit_contract::{Admitted, Code, DbStore, Halt, NoError, Refusal};
use kit_db::{At, Cause, Context, RowId};
use kit_ids::{ComplaintId, Instant, MovementId, PartyId};

use crate::case_view::{case_row, complaint_id, entity, party_of};
use crate::fault::Fault;
use crate::queries::{
    CaseParty, CloseAll, DeleteComplaint, EnterWaiting, ExpiredCases, OpenCases, QueueClosed,
    SolveAll, StopNotices,
};
use crate::{Ports, SupportError, SupportModule};

/// A closed case that is old enough to be looked at for deletion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpiredCase {
    /// The complaint.
    pub id: ComplaintId,
    /// Whose it is, against which holds are checked.
    pub party: PartyId,
    /// When its period began.
    pub closed_at: Instant,
}

/// The refusal of an interface that has no error of its own.
fn passed(fault: Fault) -> Refusal<NoError> {
    Refusal::Passed(Refusal::<SupportError>::from(fault).pass())
}

impl<P: Ports> SupportModule<P> {
    /// Closed cases whose closing lies before `before`, in the order of their IDs, after
    /// `after`. An open case is never among them.
    ///
    /// # Errors
    /// Of the database.
    pub async fn retention_due(
        &self,
        ctx: &mut Context,
        before: Instant,
        after: Option<ComplaintId>,
        limit: u32,
    ) -> Result<Vec<ExpiredCase>, Refusal<SupportError>> {
        let after = after.map(case_row);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (At(before), after, i64::from(limit));
                    Ok::<_, Fault>(rx.all::<ExpiredCases>(params).await?)
                })
            })
            .await?;
        let cases = rows.into_iter().map(|(id, party, closed)| {
            Ok(ExpiredCase {
                id: complaint_id(id)?,
                party: party_of(party)?,
                closed_at: closed.0,
            })
        });
        Ok(cases.collect::<Result<_, Fault>>()?)
    }

    /// Deletes a case for `consent`; `true` when it is gone, also when it was before. An open
    /// case, one with unknown money and one under a hold stay; a hold that is not known counts.
    ///
    /// # Errors
    /// Of the database.
    pub async fn delete_complaint(
        &self,
        ctx: &mut Context,
        complaint: ComplaintId,
    ) -> Result<bool, Refusal<SupportError>> {
        let row = case_row(complaint);
        let party = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<CaseParty>((row,)).await?) })
            })
            .await?;
        let Some((party,)) = party else {
            return Ok(true);
        };
        if self.ports.under_hold(party_of(party)?).await != Some(false) {
            return Ok(false);
        }
        let gone = ctx
            .transaction_boxed(Cause::operation("support.Delete"), |tx| {
                Box::pin(async move {
                    let gone = tx.optional::<DeleteComplaint>((row,)).await?;
                    Ok::<_, Fault>(gone.is_some_and(|g| g.0))
                })
            })
            .await?;
        Ok(gone)
    }

    /// The open cases of a party and the movements they are about: these records must not be
    /// deleted while the case is open.
    ///
    /// # Errors
    /// Of the database.
    pub async fn open_cases(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<(ComplaintId, Option<MovementId>)>, Refusal<SupportError>> {
        Ok(self.open_of(ctx, party).await?)
    }

    async fn open_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<(ComplaintId, Option<MovementId>)>, Fault> {
        let party = RowId::new(party.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenCases>((party,)).await?) })
            })
            .await?;
        rows.into_iter()
            .map(|(id, movement)| {
                let movement = movement.map(|m| MovementId::from_bytes(*m.as_bytes()));
                let movement = movement.transpose();
                let movement = movement.map_err(|_| Fault::Damaged("movement"))?;
                Ok((complaint_id(id)?, movement))
            })
            .collect()
    }

    /// Ends the conversations of the customer and stops notices; complaints and their answers
    /// stay.
    async fn close_party(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let settings = self.settings().await?;
        let owner = party.to_string();
        let row = RowId::new(party.to_bytes());
        let external = settings.external_desk;
        ctx.transaction_boxed(Cause::operation("support.Close"), |tx| {
            let owner = owner.clone();
            Box::pin(async move {
                tx.run::<EnterWaiting>((&owner,)).await?;
                tx.run::<SolveAll>((&owner,)).await?;
                let closed = tx.all::<CloseAll>((&owner,)).await?;
                if external && !closed.is_empty() {
                    let ids: Vec<RowId> = closed.iter().map(|r| r.0).collect();
                    tx.run::<QueueClosed>((&ids,)).await?;
                }
                tx.run::<StopNotices>((row,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

impl<P: Ports> ClosureParticipant for SupportModule<P> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let open = self.open_of(ctx, request.party_id).await.map_err(passed)?;
        let action =
            Code::parse("support.GetComplaint").map_err(|_| passed(Fault::Damaged("action")))?;
        let mut obligations = Vec::new();
        for (complaint, _) in open {
            obligations.push(Obligation {
                kind: ObligationKind::Other,
                reference: Some(entity(complaint).map_err(passed)?),
                action: action.clone(),
            });
        }
        Ok(ListObligationsResponse { obligations })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let closed = self.close_party(ctx, request.party_id).await;
        closed.map_err(|fault| match passed(fault) {
            Refusal::Passed(refused) => Halt::Passed(refused),
            Refusal::Module(never) => match never {},
        })?;
        Ok(CloseResponse {})
    }
}
