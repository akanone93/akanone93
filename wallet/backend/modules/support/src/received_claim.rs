// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The claim of another institution whose customer was deceived and whose money arrived here
//! (SUP-098): a case with a deadline, decided by two of the staff, never above the share of
//! the country pack and never above what arrived.

use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_contract::{Admitted, Approval, Code, EntityRef, Token, UuidText};
use kit_db::{At, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, MovementReference, PartyId};
use kit_money::{Currency, Money};

use crate::complaint::changed;
use crate::convo::uuid;
use crate::dispute_sweep::work;
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    ClaimOf, ClaimPaid, ClaimWarned, ClaimsTried, ClaimsUnpaid, ClaimsWatched, NewClaim,
    SettleClaim,
};
use crate::seal::note_text;
use crate::tricked::rule_of_tricked;
use crate::{
    ClaimPayment, DecideClaimRequest, DecideClaimResponse, Ports, RegisterClaimRequest,
    RegisterClaimResponse, RemedyAnswer, SupportClaim, SupportError, SupportModule, op,
};

fn id_of(text: &UuidText) -> Result<RowId, Fault> {
    let digits: String = text.as_str().chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("claimId"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

pub(crate) fn movement_of(row: RowId) -> Result<MovementId, Fault> {
    MovementId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("movement"))
}

fn queue_code(id: RowId) -> Result<Code, Fault> {
    Code::parse(&format!("clm:{}", uuid(id)?.as_str())).map_err(|_| Fault::Damaged("id"))
}

/// The share of the law of what arrived, rounded down.
fn most_of(received: i64, share: i32) -> Result<i64, Fault> {
    let part = received
        .checked_mul(i64::from(share))
        .and_then(|part| part.checked_div(100));
    part.ok_or(Fault::Damaged("share"))
}

impl<P: Ports> SupportModule<P> {
    async fn claim_view(&self, tx: &mut Tx<'_>, id: RowId) -> Result<SupportClaim, Fault> {
        let row = tx.optional::<ClaimOf>((id,)).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        let currency = Currency::parse(&row.5).map_err(|_| Fault::Damaged("currency"))?;
        let money = |minor: i64| Money::new(currency, minor);
        let damaged = |_| Fault::Damaged("claim");
        Ok(SupportClaim {
            claim_id: uuid(id)?,
            number: Token::parse(&row.0).map_err(damaged)?,
            claimant: Code::parse(&row.1).map_err(damaged)?,
            reference: Token::parse(&row.2).map_err(damaged)?,
            movement_id: movement_of(row.3)?,
            received: money(row.6),
            claimed: money(row.7),
            most: money(most_of(row.6, row.8)?.min(row.7)),
            due_at: row.9.0,
            granted: row.10.map(money),
            reason_code: row
                .11
                .as_deref()
                .map(Code::parse)
                .transpose()
                .map_err(damaged)?,
        })
    }

    pub(crate) async fn register_claim_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RegisterClaim>,
        request: RegisterClaimRequest,
    ) -> Result<RegisterClaimResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let staff = admitted.principal().staff_id();
        let staff = staff.ok_or_else(Fault::not_found)?;
        let settings = self.settings().await?;
        let found = self.ports.arrived_movement(request.movement_id).await;
        let arrived = found
            .ok_or_else(Fault::unanswered)?
            .ok_or_else(Fault::not_found)?;
        // Another institution than the sender learns nothing about the payment.
        if arrived.sender != request.claimant {
            return Err(Fault::not_found());
        }
        let party = RowId::new(arrived.party.to_bytes());
        self.not_conflicted(staff, party).await?;
        let claimed = request.amount.minor_units();
        let received = arrived.amount.minor_units();
        if request.amount.currency() != arrived.amount.currency()
            || claimed <= 0
            || claimed > received
        {
            return Err(Fault::invalid("amount"));
        }
        let rule = rule_of_tricked(&settings.disputes)?;
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        let now = self.clock.now();
        let due = crate::dates::due(calendar, now, rule.longest_days, rule.business_days);
        let due = due.ok_or_else(Fault::unanswered)?;
        let id = self.new_row();
        let number = MovementReference::new(&*self.random).to_string();
        let params = (
            id,
            &*number.replace('-', ""),
            request.claimant.as_str(),
            request.reference.as_str(),
            RowId::new(request.movement_id.to_bytes()),
            party,
            arrived.amount.currency().code(),
            received,
            claimed,
            i32::from(settings.disputes.tricked.receiver_share.min(100)),
            &*staff.to_string(),
            At(now),
            At(due),
        );
        // One payment and one reference are claimed once.
        if tx.run::<NewClaim>(params).await? == 0 {
            return Err(SupportError::DisputeAlreadyOpen.into());
        }
        let claim = self.claim_view(tx, id).await?;
        let answer = RegisterClaimResponse { claim };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn decide_claim_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideClaim>,
        request: DecideClaimRequest,
    ) -> Result<DecideClaimResponse, Fault> {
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
        let id = id_of(&request.claim_id)?;
        let row = tx.optional::<ClaimOf>((id,)).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        for person in [first_hand, two] {
            self.not_conflicted(person, row.4).await?;
        }
        if row.10.is_some() {
            return Err(changed());
        }
        let granted = request.amount.minor_units();
        let most = most_of(row.6, row.8)?.min(row.7);
        if request.amount.currency().code() != row.5 || granted < 0 || granted > most {
            return Err(Fault::invalid("amount"));
        }
        self.staff_text(note_text(&request.text)).await?;
        let statement = self.keys.seal(id, note_text(&request.text).as_bytes())?;
        let params = (
            id,
            granted,
            request.reason_code.as_str(),
            &*statement,
            &*first_hand.to_string(),
            &*two.to_string(),
        );
        if tx.run::<SettleClaim>(params).await? == 0 {
            return Err(changed());
        }
        let claim = self.claim_view(tx, id).await?;
        let answer = DecideClaimResponse { claim };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    /// Queues what is new, reminds staff of its time and pays what was granted.
    pub(crate) async fn watch_claims(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ClaimsWatched>(()).await?) })
            })
            .await?;
        for (id, movement, party, due, level) in rows {
            let (reason, priority) = match level {
                1 => ("claim_received", QueuePriority::Normal),
                2 => ("claim_half", QueuePriority::High),
                3 => ("claim_near", QueuePriority::Critical),
                _ => ("claim_overdue", QueuePriority::Critical),
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.received_claim",
                "watch_claims 1",
                Moment::BeforeSending,
            ));
            let taken = if level == 5 {
                self.ports.withdraw_case(queue_code(id)?).await
            } else {
                let party = PartyId::from_bytes(*party.as_bytes());
                let subject = EntityRef::parse(&movement_of(movement)?.to_string());
                let item = QueueItem {
                    id: queue_code(id)?,
                    kind: QueueKind::Disputes,
                    subject_id: subject.map_err(|_| Fault::Damaged("id"))?,
                    party_id: Some(party.map_err(|_| Fault::Damaged("party"))?),
                    priority,
                    deadline_at: Some(due.0),
                    reason_code: Code::parse(reason).map_err(|_| Fault::Damaged("code"))?,
                };
                self.ports.queue_case(item).await
            };
            if taken.is_some() {
                self.boundaries.step_boundary(Boundary::new(
                    "support.received_claim",
                    "watch_claims 2",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(work(), |tx| {
                    Box::pin(
                        async move { Ok::<_, Fault>(tx.run::<ClaimWarned>((id, level)).await?) },
                    )
                })
                .await?;
            }
        }
        self.pay_claims(ctx).await
    }

    async fn pay_claims(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ClaimsUnpaid>(()).await?) })
            })
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let ids: Vec<RowId> = rows.iter().map(|row| row.0).collect();
        self.boundaries.step_boundary(Boundary::new(
            "support.received_claim",
            "pay_claims 1",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(work(), |tx| {
            let ids = &*ids;
            Box::pin(async move { Ok::<_, Fault>(tx.run::<ClaimsTried>((ids,)).await?) })
        })
        .await?;
        for (id, movement, currency, granted, claimant, reference) in rows {
            let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
            let payment = ClaimPayment {
                claim: uuid(id)?,
                claimant: Code::parse(&claimant).map_err(|_| Fault::Damaged("claimant"))?,
                reference,
                movement: movement_of(movement)?,
                amount: Money::new(currency, granted),
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.received_claim",
                "pay_claims 2",
                Moment::BeforeSending,
            ));
            // A refusal of the owner of the money stays open for staff: it was granted.
            let Some(RemedyAnswer::Done {
                movement,
                completed,
                ..
            }) = self.ports.pay_claim(payment).await
            else {
                continue;
            };
            let paid = RowId::new(movement.to_bytes());
            self.boundaries.step_boundary(Boundary::new(
                "support.received_claim",
                "pay_claims 3",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<ClaimPaid>((id, paid, completed)).await?)
                })
            })
            .await?;
        }
        Ok(())
    }
}
