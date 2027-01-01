// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signatures of an adjustment and its way to `movement` (`OPS-063`, `OPS-067`).

use crate::adjust::covered;
use crate::adjust_view::{Adjustment, SIGNS, shown};
use crate::books::journal;
use crate::entry::Entry;
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::StaffAct;
use crate::peers::{ActFault, Peers};
use crate::queries::{ApproveRow, ExpireAdjustments, PostRow, Related};
use crate::tick::Pending;
use crate::view::{staff_of, uuid};
use crate::{
    ApproveAdjustmentRequest, ApproveAdjustmentResponse, OpsAdjustmentPosted, OpsError, OpsEvent,
    op,
};
use kit_contract::{Admitted, Principal};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, StaffId};

const APPROVE: &str = "ops.ApproveAdjustment";

impl<P: Peers> OpsModule<P> {
    /// The checks of one signature; what the database can check it checks again.
    pub(crate) async fn may_sign(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        kept: &Adjustment,
    ) -> Result<(), Fault> {
        let right = if kept.state == "second_approved" {
            SIGNS[1]
        } else {
            SIGNS[0]
        };
        if !principal
            .evidence()
            .signed()
            .is_some_and(|s| s.holds(right))
        {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let entry = self.about(principal, APPROVE, kept);
        for party in &kept.parties {
            let party = PartyId::parse(party).map_err(|_| DAMAGED)?;
            self.open_to(context, principal, person, party, &entry)
                .await?;
        }
        let (signer, preparer) = (person.to_string(), kept.preparer.clone());
        let first = kept.first.clone().unwrap_or_default();
        let parties = kept.parties.clone();
        let related = context
            .read_boxed(|rx| {
                let (signer, preparer) = (signer.clone(), preparer.clone());
                let (first, parties) = (first.clone(), parties.clone());
                Box::pin(async move {
                    let values = (&*signer, &*preparer, &*first, parties.as_slice());
                    Ok::<_, Fault>(rx.optional::<Related>(values).await?)
                })
            })
            .await?;
        if related.is_none_or(|(related,)| related) {
            self.log(context, entry.refused("WLT-2511")).await?;
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if !kept.entered {
            self.log(context, entry.refused("WLT-2520")).await?;
            return Err(Fault::Own(OpsError::AmountNotConfirmed));
        }
        // What is signed is what is kept, and the accounts still cover it.
        let text = uuid(*kept.id.as_bytes())?.to_string();
        let written = journal(&text, kept.currency, &kept.reason, &kept.case, &kept.lines);
        if self.peers.digest(&written)[..] != kept.hash[..] {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        // The door has checked who has signed; only this module knows the journal that both of
        // them have to have signed (`OPS-062`).
        let doubly = principal.staff_signatures();
        if doubly.len() != 2 || doubly.iter().any(|one| one.digest[..] != kept.hash[..]) {
            self.log(context, entry.refused("WLT-2509")).await?;
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        let accounts = self
            .peers
            .accounts(principal, kept.currency, &kept.lines)
            .await?;
        covered(&accounts)
    }

    /// Submits an approved adjustment to `movement` under its own ID, so that it is booked
    /// once. `false` where no answer came.
    pub(crate) async fn submit(
        &self,
        context: &mut Context,
        principal: &Principal,
        kept: &Adjustment,
    ) -> Result<bool, Fault> {
        let key = uuid(*kept.id.as_bytes())?.to_string();
        let written = journal(&key, kept.currency, &kept.reason, &kept.case, &kept.lines);
        if self.peers.digest(&written)[..] != kept.hash[..] {
            return Err(DAMAGED);
        }
        let posted = self
            .peers
            .post(principal, &written, &kept.change, &key)
            .await;
        let entry = self.about(principal, "ops.PostAdjustment", kept);
        match posted {
            Ok(movement) => {
                self.note_posted(context, kept, movement, entry).await?;
                Ok(true)
            }
            Err(ActFault::Lost) => Ok(false),
            Err(ActFault::Refused(refused)) => {
                let entry = entry.refused(&refused.failure.code().to_string());
                let id = kept.id;
                let boundary = Boundary::new("ops.Submit", "store", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                context
                    .transaction_boxed(Cause::operation(APPROVE), |tx| {
                        let entry = entry.clone();
                        Box::pin(async move {
                            if tx.run::<PostRow>((id, "failed", None)).await? == 1 {
                                entry.write(tx).await?;
                            }
                            Ok::<_, Fault>(())
                        })
                    })
                    .await?;
                Err(Fault::Passed(Box::new(refused)))
            }
        }
    }

    pub(crate) async fn note_posted(
        &self,
        context: &mut Context,
        kept: &Adjustment,
        movement: MovementId,
        entry: Entry,
    ) -> Result<(), Fault> {
        let event = OpsAdjustmentPosted {
            adjustment_id: uuid(*kept.id.as_bytes())?,
            movement_id: movement,
            amount: kit_money::Money::new(kept.currency, kept.amount),
            reason_code: kit_contract::Code::parse(&kept.reason).map_err(|_| DAMAGED)?,
        };
        let (id, movement) = (kept.id, movement.to_string());
        let boundary = Boundary::new("ops.NotePosted", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(APPROVE), |tx| {
                let (event, entry) = (event.clone(), entry.clone());
                let movement = movement.clone();
                Box::pin(async move {
                    let values = (id, "posted", Some(&*movement));
                    if tx.run::<PostRow>(values).await? == 1 {
                        let subject = event.adjustment_id.to_string();
                        let event = OpsEvent::AdjustmentPosted(event);
                        kit_events::write(tx, &subject, &event).await?;
                        entry.write(tx).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await
    }

    pub(crate) async fn post_again(
        &self,
        context: &mut Context,
        principal: &Principal,
        id: RowId,
    ) -> Result<bool, Fault> {
        let kept = self.adjustment_of(context, id, "").await?;
        if kept.state != "approved" {
            return Ok(true);
        }
        match self.submit(context, principal, &kept).await {
            // A refusal of a later try does not say what became of the first one.
            Err(Fault::Passed(_)) => Ok(true),
            other => other,
        }
    }

    pub(crate) async fn adjustment_approve(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ApproveAdjustment>,
        request: ApproveAdjustmentRequest,
    ) -> Result<ApproveAdjustmentResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let signer = person.to_string();
        let once = Once::of(&*self.peers, admitted, &request)?;
        self.mark(context, APPROVE, once).await?;
        let id = row(&request.adjustment_id.to_string()).ok_or(DAMAGED)?;
        let kept = self.adjustment_of(context, id, &signer).await?;
        if kept.preparer == signer {
            let entry = self.about(principal, APPROVE, &kept).refused("WLT-2511");
            self.log(context, entry).await?;
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if kept.change != request.change_id.to_string() {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        let own_first = kept.first.as_deref() == Some(&*signer);
        if kept.state != "posted" {
            let subject = request.adjustment_id.to_string();
            let act = StaffAct {
                action: APPROVE,
                subject: &subject,
                key: &subject,
            };
            self.cleared(context, principal, act, APPROVE).await?;
        }
        match kept.state.as_str() {
            "prepared" => self.sign(context, principal, person, &kept).await?,
            "second_approved" if !own_first => {
                self.sign(context, principal, person, &kept).await?;
            }
            "second_approved" | "approved" | "posted" => {}
            _ => return Err(Fault::Own(OpsError::ProposalStale)),
        }
        let now = self.adjustment_of(context, id, &signer).await?;
        if now.state == "approved" && !self.submit(context, principal, &now).await? {
            self.later(principal, Pending::Adjustment(id));
        }
        let now = self.adjustment_of(context, id, &signer).await?;
        Ok(ApproveAdjustmentResponse {
            adjustment: shown(&now, principal)?,
        })
    }

    /// One signature, counted once also when two come at the same moment (`OPS-067`).
    pub(crate) async fn sign(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        kept: &Adjustment,
    ) -> Result<(), Fault> {
        self.may_sign(context, principal, person, kept).await?;
        let entry = self.about(principal, APPROVE, kept);
        let (id, signer, state) = (kept.id, person.to_string(), kept.state.clone());
        let boundary = Boundary::new("ops.Sign", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(APPROVE), |tx| {
                let (entry, signer, state) = (entry.clone(), signer.clone(), state.clone());
                Box::pin(async move {
                    // Nothing changes where another signature came first.
                    if tx.run::<ApproveRow>((id, &signer, &state)).await? == 1 {
                        entry.write(tx).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await
    }

    /// Ends what waited too long for its signatures.
    pub(crate) async fn expire_adjustments(&self, context: &mut Context) -> Result<(), Fault> {
        let boundary = Boundary::new("ops.ExpireAdjustments", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::job("ops.ExpireAdjustments"), |tx| {
                Box::pin(async move {
                    for (id,) in tx.take::<ExpireAdjustments>(()).await? {
                        let id = uuid(*id.as_bytes())?.to_string();
                        let entry = Entry::of_system(self, "ops.ExpireAdjustment", &id);
                        entry.subject(&id).write(tx).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await
    }
}
