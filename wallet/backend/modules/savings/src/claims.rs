// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Claims and the money of insurers (`SAV-065`). A claim is sent once under its own ID; one
//! payment reference of an insurer is one `partner_payout`, always to the holder.

use jiff::ToSpan;
use kit_contract::{Admitted, Refusal, UuidText};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, PrivateTextId, SavingsId};
use kit_money::{Currency, Money};
use serde_json::json;

use crate::common::{date, id, rid, row};
use crate::fault::{Fault, NOT_FOUND, refusal};
use crate::goal_money::asker;
use crate::insurance::code;
use crate::insurance_row::{Claim, Payment, Policy, change, change_told, rows, uuid_of};
use crate::insurer::{ClaimReport, ClaimSent};
use crate::ports::{MoveKind, Moved, Outside, Transfer};
use crate::queries::{
    AnswerClaim, ClaimById, ClaimByKey, ClaimsDue, EndPayment, MoveClaim, NewClaim, NoteEnquiry,
    NotePaymentOfInsurer, PaymentsOpen,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::{SavingsEvent, whose_now};
use crate::{
    AnswerClaimRequest, AnswerClaimResponse, FileClaimRequest, FileClaimResponse, GetClaimResponse,
    SavingsClaimChanged, SavingsError, SavingsModule, op,
};

/// What a payment of an insurer names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsurerReference {
    /// A returned premium.
    Policy(SavingsId),
    /// Money for a claim, by its UUID.
    Claim(String),
}

/// Money of an insurer that has arrived in the collecting account.
#[derive(Clone, Debug)]
pub struct InsurerPayment {
    /// The reference of this payment at the insurer.
    pub payment_ref: String,
    /// What it is for.
    pub reference: InsurerReference,
    /// The amount.
    pub amount: Money,
}

impl<O: Outside> SavingsModule<O> {
    async fn stored_claim(&self, ctx: &mut Context, claim: &str) -> Result<Claim, Fault> {
        let key = row(claim).ok_or(NOT_FOUND)?;
        let found: Vec<Claim> = rows!(ctx, ClaimById, (key,))?;
        found.into_iter().next().ok_or(NOT_FOUND)
    }

    pub(crate) async fn get_claim_flow(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        claim: &UuidText,
    ) -> Result<GetClaimResponse, Fault> {
        let found = self.stored_claim(ctx, claim.as_str()).await?;
        if let Some(own) = party {
            self.own_policy(ctx, own, found.policy()?).await?;
        }
        Ok(GetClaimResponse {
            claim: found.shown()?,
        })
    }

    /// Answers and photographs are those of the person who sends them.
    async fn owned(
        &self,
        party: PartyId,
        answers: PrivateTextId,
        photos: &[UuidText],
    ) -> Result<String, Fault> {
        if !self.outside.owns_text(party, answers).await? {
            return Err(NOT_FOUND);
        }
        for photo in photos {
            if !self.outside.owns_document(party, photo.as_str()).await? {
                return Err(NOT_FOUND);
            }
        }
        let list: Vec<&str> = photos.iter().map(UuidText::as_str).collect();
        Ok(list.join(" "))
    }

    pub(crate) async fn file_claim_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::FileClaim>,
        request: FileClaimRequest,
    ) -> Result<FileClaimResponse, Fault> {
        let (once, party) = asker(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let policy = self.own_policy(ctx, party, request.policy_id).await?;
        let photos = self
            .owned(party, request.answers_ref, &request.photo_refs)
            .await?;
        let key = once.request_key();
        let fresh = fresh_id(&*self.clock, &*self.random);
        let wanted = json!({"id": uuid_text(*fresh.as_bytes()), "policy": policy.id,
            "holder": uuid_text(party.to_bytes()), "event": request.event_date.to_string(),
            "today": self.outside.today().to_string(),
            "answers": uuid_text(request.answers_ref.to_bytes()), "photos": photos,
            "key": key, "content": once.content});
        let made = change!(self, ctx, NewClaim, "claim", wanted)?;
        match made.as_str() {
            "OTHER" => return Err(GeneralError::KeyReused.into()),
            "NOT_COVERED" => return Err(SavingsError::ClaimNotAllowed.into()),
            _ => {}
        }
        let stored: Vec<Claim> = rows!(ctx, ClaimByKey, (key.as_str(),))?;
        let stored = stored.into_iter().next().ok_or(Fault::Damaged)?;
        if stored.request_content != once.content {
            return Err(GeneralError::KeyReused.into());
        }
        // Without an answer the claim stays `sending` and the job sends it.
        match self.follow_claim(ctx, &stored).await {
            Ok(()) | Err(Fault::Unanswered) => {}
            Err(other) => return Err(other),
        }
        let answer = FileClaimResponse {
            claim: self.stored_claim(ctx, &stored.id).await?.shown()?,
        };
        self.kept(ctx, &once, answer).await
    }

    fn sent(c: &Claim) -> Result<ClaimSent, Fault> {
        Ok(ClaimSent {
            claim: c.id.clone(),
            policy: c.policy()?,
            event: date(&c.event_date)?,
            answers: c.answers()?,
            photos: c.photos(),
        })
    }

    /// One step of the diagram, told once.
    async fn move_claim(
        &self,
        ctx: &mut Context,
        claim: &str,
        (from, to): (&str, &str),
        amount: Option<i64>,
    ) -> Result<(), Fault> {
        let row = crate::common::row(claim).ok_or(Fault::Damaged)?;
        let event = SavingsEvent::ClaimChanged(SavingsClaimChanged {
            party_ids: whose_now(ctx, row).await?,
            claim_id: UuidText::parse(claim).map_err(|_| Fault::Damaged)?,
            state: code(to)?,
        });
        let args = json!({"id": claim, "from": from, "to": to, "amount": amount});
        change_told!(
            self,
            ctx,
            MoveClaim,
            "move_claim",
            args,
            claim.to_owned(),
            event
        )?;
        Ok(())
    }

    /// Sends what the insurer has not heard of, and takes over what it says. It alone decides.
    async fn follow_claim(&self, ctx: &mut Context, c: &Claim) -> Result<(), Fault> {
        let now = self.clock.now().to_string();
        change!(
            self,
            ctx,
            NoteEnquiry,
            "enquiry",
            json!({"id": c.id, "now": now})
        )?;
        let facts = self.outside.insurance_claim(&c.id).await?;
        if c.state == "sending" {
            if facts.state == ClaimReport::Absent {
                self.boundaries.step_boundary(Boundary::new(
                    "Claim",
                    "send",
                    Moment::BeforeSending,
                ));
                self.outside.insurance_file(&Self::sent(c)?).await?;
                self.boundaries.step_boundary(Boundary::new(
                    "Claim",
                    "send",
                    Moment::BeforeStoring,
                ));
            }
            return self
                .move_claim(ctx, &c.id, ("sending", "received"), None)
                .await;
        }
        let amount = facts.amount.map(Money::minor_units);
        let next = match (c.state.as_str(), facts.state) {
            ("received", ClaimReport::InformationNeeded) => "information_needed",
            ("received", ClaimReport::Accepted | ClaimReport::Paid) => "accepted",
            ("received", ClaimReport::Declined) => "declined",
            ("information_needed", ClaimReport::Closed) => "closed",
            ("accepted", ClaimReport::Paid) => "paid",
            _ => return Ok(()),
        };
        self.move_claim(ctx, &c.id, (&c.state, next), amount).await
    }

    /// Asks for every claim whose `savings.claimEnquiryInterval` has passed.
    pub(crate) async fn follow_claims(&self, ctx: &mut Context) -> Result<(), Fault> {
        let hours = i64::from(self.outside.settings().claim_enquiry_hours);
        let before = jiff::Timestamp::from_millisecond(self.clock.now().unix_millis())
            .and_then(|now| now.checked_sub(hours.hours()))
            .map_err(|_| Fault::Damaged)?
            .to_string();
        let due: Vec<Claim> = rows!(ctx, ClaimsDue, (before.as_str(),))?;
        for c in &due {
            match self.follow_claim(ctx, c).await {
                Ok(()) | Err(Fault::Unanswered) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }

    pub(crate) async fn answer_claim_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerClaim>,
        request: AnswerClaimRequest,
    ) -> Result<AnswerClaimResponse, Fault> {
        let (once, party) = asker(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let found = self.stored_claim(ctx, request.claim_id.as_str()).await?;
        self.own_policy(ctx, party, found.policy()?).await?;
        let photos = self
            .owned(party, request.answers_ref, &request.photo_refs)
            .await?;
        if found.state == "information_needed" {
            let mut sent = Self::sent(&found)?;
            sent.answers = request.answers_ref;
            sent.photos = photos.split_whitespace().map(str::to_owned).collect();
            self.boundaries
                .step_boundary(Boundary::new("Claim", "add", Moment::BeforeSending));
            let policy = sent.policy;
            let added = self.outside.insurance_add(&sent).await;
            added.map_err(|_| Fault::Pending(policy))?;
            self.boundaries
                .step_boundary(Boundary::new("Claim", "add", Moment::BeforeStoring));
        }
        let args = json!({"id": found.id, "key": once.request_key(), "content": once.content,
            "answers": uuid_text(request.answers_ref.to_bytes()), "photos": photos});
        let event = SavingsEvent::ClaimChanged(SavingsClaimChanged {
            party_ids: vec![party],
            claim_id: request.claim_id.clone(),
            state: code("received")?,
        });
        let subject = found.id.clone();
        match change_told!(self, ctx, AnswerClaim, "answer", args, subject, event)?.as_str() {
            "DONE" | "AGAIN" => {}
            "OTHER" => return Err(GeneralError::KeyReused.into()),
            _ if matches!(found.state.as_str(), "sending" | "received") => {
                return Err(SavingsError::ProviderPending.into());
            }
            _ => return Err(SavingsError::ClaimNotAllowed.into()),
        }
        let answer = AnswerClaimResponse {
            claim: self.stored_claim(ctx, &found.id).await?.shown()?,
        };
        self.kept(ctx, &once, answer).await
    }

    /// Takes over money of an insurer. A second report of the same reference has no effect;
    /// what does not fit its claim or policy is left for staff.
    ///
    /// # Errors
    /// `WLT-0004` for an unknown policy or claim. The general refusal while the claim is not
    /// yet decided or a module does not answer: the report is delivered again.
    pub async fn insurer_paid(
        &self,
        ctx: &mut Context,
        payment: InsurerPayment,
    ) -> Result<(), Refusal<SavingsError>> {
        let work = self.take_payment(ctx, payment);
        work.await.map_err(refusal)
    }

    async fn take_payment(&self, ctx: &mut Context, payment: InsurerPayment) -> Result<(), Fault> {
        let reference = payment.payment_ref.as_str();
        if payment.amount.minor_units() <= 0 || reference.is_empty() || reference.len() > 64 {
            return Err(GeneralError::NotAllowed.into());
        }
        let (policy, claim) = match &payment.reference {
            InsurerReference::Policy(id) => (*id, None),
            InsurerReference::Claim(claim) => {
                let found = self.stored_claim(ctx, claim).await?;
                if matches!(found.state.as_str(), "sending" | "received") {
                    self.follow_claim(ctx, &found).await?;
                }
                (found.policy()?, Some(found.id))
            }
        };
        let p = self.policy(ctx, rid!(policy)).await?;
        if claim.is_none() && p.cancel_asked {
            self.follow_policy(ctx, &p).await?;
        }
        let args = json!({"ref": reference, "policy": uuid_of(policy), "claim": claim,
            "amount": payment.amount.minor_units(),
            "currency": payment.amount.currency().code()});
        match change!(self, ctx, NotePaymentOfInsurer, "payment", args)?.as_str() {
            "PAY" => self.book_payments(ctx).await,
            "PAID" => Ok(()),
            "WAIT" => Err(Fault::Unanswered),
            _ => Ok(self.outside.tell_staff(policy).await?),
        }
    }

    /// Books every payment that was found good, each once under its reference.
    pub(crate) async fn book_payments(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open: Vec<Payment> = rows!(ctx, PaymentsOpen, ())?;
        for payment in &open {
            match self.book_payment(ctx, payment).await {
                Ok(()) | Err(Fault::Unanswered) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }

    async fn book_payment(&self, ctx: &mut Context, payment: &Payment) -> Result<(), Fault> {
        let policy: SavingsId = id!(SavingsId, &payment.policy_id)?;
        let p: Policy = self.policy(ctx, rid!(policy)).await?;
        let amount = p.money(payment.amount)?;
        let currency: Currency = amount.currency();
        let Some(wallet) = self.outside.own_wallet(p.holder()?, currency).await? else {
            return Ok(self.outside.tell_staff(policy).await?);
        };
        let transfer = Transfer {
            key: format!("insurer-payment:{}", payment.reference),
            kind: MoveKind::PartnerPayout,
            from: None,
            to: Some(wallet),
            object: policy,
            group: None,
            amount,
            interest: p.money(0)?,
            tax: p.money(0)?,
        };
        let known = self.outside.outcome(&transfer.key).await?;
        let moved = if let Some(known) = known {
            known
        } else {
            self.boundaries.step_boundary(Boundary::new(
                "InsurerPayment",
                "book",
                Moment::BeforeSending,
            ));
            let moved = self.outside.submit(&transfer).await?;
            self.boundaries.step_boundary(Boundary::new(
                "InsurerPayment",
                "book",
                Moment::BeforeStoring,
            ));
            moved
        };
        let to = match moved {
            Moved::Done(_) => "paid",
            Moved::Refused | Moved::Stopped => "refused",
        };
        if matches!(moved, Moved::Refused | Moved::Stopped) {
            self.outside.tell_staff(policy).await?;
        } else if let Some(claim) = &payment.claim_id {
            self.move_claim(ctx, claim, ("accepted", "paid"), None)
                .await?;
        }
        let args = json!({"ref": payment.reference, "to": to});
        change!(self, ctx, EndPayment, "end_payment", args)?;
        Ok(())
    }
}
