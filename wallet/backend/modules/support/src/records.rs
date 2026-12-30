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
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, DisputeId, Instant, MovementId, PartyId};

use crate::case_view::{case_row, complaint_id, entity, party_of};
use crate::dispute_row::{dispute_row, subject};
use crate::fault::Fault;
use crate::queries::{
    CaseParty, CloseAll, DeleteComplaint, DeleteDispute, DisputeParty, EnterWaiting, ExpiredCases,
    ExpiredDisputes, OpenCases, OpenDisputes, QueueClosed, SolveAll, StopNotices,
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
        self.boundaries.step_boundary(Boundary::new(
            "support.records",
            "delete_complaint 1",
            Moment::BeforeChange,
        ));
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

    async fn open_disputes_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<(DisputeId, MovementId)>, Fault> {
        let party = RowId::new(party.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenDisputes>((party,)).await?) })
            })
            .await?;
        rows.into_iter()
            .map(|(id, movement)| {
                let id = DisputeId::from_bytes(*id.as_bytes());
                let movement = MovementId::from_bytes(*movement.as_bytes());
                Ok((
                    id.map_err(|_| Fault::Damaged("dispute"))?,
                    movement.map_err(|_| Fault::Damaged("movement"))?,
                ))
            })
            .collect()
    }

    /// The open disputes of a party and their movements: these records must not be deleted
    /// while the dispute is open (SUP-086).
    ///
    /// # Errors
    /// Of the database.
    pub async fn open_disputes(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<(DisputeId, MovementId)>, Refusal<SupportError>> {
        Ok(self.open_disputes_of(ctx, party).await?)
    }

    /// Closed disputes before `before`, after `after`, for `consent`.
    ///
    /// # Errors
    /// Of the database.
    pub async fn expired_disputes(
        &self,
        ctx: &mut Context,
        before: Instant,
        after: Option<DisputeId>,
        limit: u32,
    ) -> Result<Vec<(DisputeId, PartyId, Instant)>, Refusal<SupportError>> {
        let after = after.map(dispute_row);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (At(before), after, i64::from(limit));
                    Ok::<_, Fault>(rx.all::<ExpiredDisputes>(params).await?)
                })
            })
            .await?;
        let found = rows.into_iter().map(|(id, party, closed)| {
            let id = DisputeId::from_bytes(*id.as_bytes());
            let id = id.map_err(|_| Fault::Damaged("dispute"))?;
            Ok((id, party_of(party)?, closed.0))
        });
        Ok(found.collect::<Result<_, Fault>>()?)
    }

    /// Deletes a dispute for `consent`; `true` when it is gone, also when it was before. One
    /// that is open, has open money or is under a hold stays; a hold not known counts.
    ///
    /// # Errors
    /// Of the database.
    pub async fn delete_dispute(
        &self,
        ctx: &mut Context,
        dispute: DisputeId,
    ) -> Result<bool, Refusal<SupportError>> {
        let row = dispute_row(dispute);
        let party = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<DisputeParty>((row,)).await?) })
            })
            .await?;
        let Some((party,)) = party else {
            return Ok(true);
        };
        if self.ports.under_hold(party_of(party)?).await != Some(false) {
            return Ok(false);
        }
        self.boundaries.step_boundary(Boundary::new(
            "support.records",
            "delete_dispute 1",
            Moment::BeforeChange,
        ));
        let gone = ctx
            .transaction_boxed(Cause::operation("support.Delete"), |tx| {
                Box::pin(async move {
                    let gone = tx.optional::<DeleteDispute>((row,)).await?;
                    Ok::<_, Fault>(gone.is_some_and(|g| g.0))
                })
            })
            .await?;
        Ok(gone)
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
        self.boundaries.step_boundary(Boundary::new(
            "support.records",
            "close_party 1",
            Moment::BeforeChange,
        ));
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
        let disputes = self.open_disputes_of(ctx, request.party_id).await;
        let complaints = open
            .into_iter()
            .map(|(id, _)| Ok(("support.GetComplaint", entity(id)?)));
        let disputes = disputes.map_err(passed)?.into_iter();
        let disputes = disputes.map(|(id, _)| Ok(("support.GetDispute", subject(id)?)));
        let mut obligations = Vec::new();
        for found in complaints.chain(disputes) {
            let (action, reference) = found.map_err(|fault: Fault| passed(fault))?;
            let action = Code::parse(action).map_err(|_| passed(Fault::Damaged("action")))?;
            obligations.push(Obligation {
                kind: ObligationKind::Other,
                reference: Some(reference),
                action,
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
