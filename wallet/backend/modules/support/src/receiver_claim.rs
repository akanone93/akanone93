// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The claim on a receiver who had spent what a reversal took back (MOV-043): a case without a
//! booking. This module never takes the money. Two of the staff end the case, with the payment
//! that settled it or given up.

use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_contract::{Admitted, Approval, Code, EntityRef, Refusal};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};
use kit_money::{Currency, Money};

use crate::complaint::changed;
use crate::dispute_sweep::work;
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    EndReceiverClaim, OpenReceiverClaim, ReceiverClaimOf, ReceiverClaimQueued,
    ReceiverClaimsWatched,
};
use crate::received_claim::movement_of;
use crate::seal::note_text;
use crate::{
    CloseReceiverClaimRequest, CloseReceiverClaimResponse, Ports, SupportError, SupportModule,
    SupportReceiverClaim, op,
};

const GIVEN_UP: &str = "given_up";

fn row(movement: MovementId) -> RowId {
    RowId::new(movement.to_bytes())
}

fn party_of(party: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))
}

impl<P: Ports> SupportModule<P> {
    /// `movement.linked` of a reversal names what the receiver no longer had: one case for it.
    ///
    /// # Errors
    /// While `movement` does not answer; the event is then told again.
    pub async fn receiver_owes(
        &self,
        ctx: &mut Context,
        reversal: MovementId,
        original: MovementId,
        amount: Money,
    ) -> Result<(), Refusal<SupportError>> {
        // The receiver is who gives in the reversal; one who is no customer has no name here.
        let found = self.ports.event_movement(reversal).await;
        let found = found.ok_or_else(Fault::unanswered)?;
        let party = found.map(|found| RowId::new(found.party.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "support.receiver_claim",
            "receiver_owes 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                let code = amount.currency().code();
                let units = amount.minor_units();
                let claim = (row(reversal), row(original), party, code, units);
                tx.run::<OpenReceiverClaim>(claim).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    pub(crate) async fn close_receiver_claim_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CloseReceiverClaim>,
        request: CloseReceiverClaimRequest,
    ) -> Result<CloseReceiverClaimResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let first_hand = admitted.principal().staff_id();
        let first_hand = first_hand.ok_or_else(Fault::not_found)?;
        admitted
            .demand(&[Approval::FourEyes, Approval::Reason])
            .map_err(Fault::General)?;
        let signed = admitted.evidence().signed();
        let two = signed.and_then(kit_contract::Signed::second);
        let two = two.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let id = row(request.movement_id);
        let stored = tx.optional::<ReceiverClaimOf>((id,)).await?;
        let (original, party, currency, amount, opened_at, done, _) =
            stored.ok_or_else(Fault::not_found)?;
        if let Some(party) = party {
            for person in [first_hand, two] {
                self.not_conflicted(person, party).await?;
            }
        }
        if done.is_some() {
            return Err(changed());
        }
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        let amount = Money::new(currency, amount);
        let result = request.result_code.as_str();
        match (result, request.paid_by) {
            (GIVEN_UP, None) => {}
            ("repaid" | "ordered", Some(paid)) => {
                let own = paid != request.movement_id && row(paid) != original;
                let party = party.map(party_of).transpose()?;
                let party = party.filter(|_| own).ok_or(Fault::invalid("paidBy"))?;
                self.settles(paid, party, amount, opened_at.0).await?;
            }
            (GIVEN_UP | "repaid" | "ordered", _) => return Err(Fault::invalid("paidBy")),
            _ => return Err(Fault::invalid("resultCode")),
        }
        self.staff_text(note_text(&request.text)).await?;
        let sealed = self.keys.seal(id, note_text(&request.text).as_bytes())?;
        let (hand, second) = (first_hand.to_string(), two.to_string());
        let paid_by = request.paid_by.map(row);
        let end = (id, result, paid_by, &*sealed, &*hand, &*second);
        // It was ended meanwhile, or the payment has settled another claim.
        if tx.run::<EndReceiverClaim>(end).await? == 0 {
            return Err(changed());
        }
        let claim = SupportReceiverClaim {
            movement_id: request.movement_id,
            original_id: movement_of(original)?,
            amount,
            opened_at: opened_at.0,
            result_code: Some(request.result_code),
            paid_by: request.paid_by,
        };
        let answer = CloseReceiverClaimResponse { claim };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    /// Whether this payment is one of the receiver, completed after the claim began, over the
    /// whole of it.
    async fn settles(
        &self,
        paid: MovementId,
        party: PartyId,
        amount: Money,
        opened: kit_ids::Instant,
    ) -> Result<(), Fault> {
        let found = self.ports.event_movement(paid).await;
        let found = found.ok_or_else(Fault::unanswered)?;
        let fits = found.is_some_and(|found| {
            let movement = found.movement;
            found.party == party
                && movement.amount.currency() == amount.currency()
                && movement.amount.minor_units() >= amount.minor_units()
                && movement.created_at >= opened
        });
        if !fits {
            return Err(Fault::invalid("paidBy"));
        }
        let state = self.ports.movement_state(&party.to_string(), paid).await;
        if state.ok_or_else(Fault::unanswered)?.as_str() != "completed" {
            return Err(Fault::invalid("paidBy"));
        }
        Ok(())
    }

    /// Puts what is new before staff and takes away what has ended.
    pub(crate) async fn watch_receiver_claims(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ReceiverClaimsWatched>(()).await?) })
            })
            .await?;
        for (id, party, ended) in rows {
            let movement = movement_of(id)?.to_string();
            let code = Code::parse(&format!("owe:{movement}"));
            let code = code.map_err(|_| Fault::Damaged("id"))?;
            self.boundaries.step_boundary(Boundary::new(
                "support.receiver_claim",
                "watch_receiver_claims 1",
                Moment::BeforeSending,
            ));
            let taken = if ended {
                self.ports.withdraw_case(code).await
            } else {
                let item = QueueItem {
                    id: code,
                    kind: QueueKind::Disputes,
                    subject_id: EntityRef::parse(&movement).map_err(|_| Fault::Damaged("id"))?,
                    party_id: party.map(party_of).transpose()?,
                    priority: QueuePriority::Normal,
                    deadline_at: None,
                    reason_code: Code::parse("receiver_owes")
                        .map_err(|_| Fault::Damaged("code"))?,
                };
                self.ports.queue_case(item).await
            };
            if taken.is_none() {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "support.receiver_claim",
                "watch_receiver_claims 2",
                Moment::BeforeStoring,
            ));
            let queued = if ended { 2 } else { 1 };
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<ReceiverClaimQueued>((id, queued)).await?)
                })
            })
            .await?;
        }
        Ok(())
    }
}
