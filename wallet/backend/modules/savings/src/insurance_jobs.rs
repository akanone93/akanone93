// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The life of a policy: consent to renew, cancellation, premiums, lapse and end (`SAV-063`,
//! `SAV-064`). A premium is one row for its due date, so no run pays it twice.

use jiff::civil::Date;
use kit_contract::{Admitted, Approval, Refusal};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::SavingsId;
use serde_json::json;

use crate::common::{date, row};
use crate::deposit_row::business;
use crate::fault::{Fault, refusal};
use crate::goal_money::asker;
use crate::insurance_row::{Policy, change, change_told, rows};
use crate::insurer::{Cancellation, Cover, CoverState};
use crate::ports::{Mandate, Moved, Outside};
use crate::queries::{
    AskCancel, ClaimPremium, EndPremium, EndRenewal, MandateGone, MandatesEnding, NoteUnpaid,
    PlanRenewal, PoliciesOpen, RefuseCancel, SetRenewal,
};
use crate::tell::SavingsEvent;
use crate::{
    CancelPolicyRequest, CancelPolicyResponse, SavingsError, SavingsModule, SavingsPremiumFailed,
    SetAutoRenewRequest, SetAutoRenewResponse, op,
};

impl<O: Outside> SavingsModule<O> {
    fn policy_step(&self, step: &'static str, moment: Moment) {
        self.boundaries
            .step_boundary(Boundary::new("Policy", step, moment));
    }

    pub(crate) async fn set_auto_renew_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetAutoRenew>,
        request: SetAutoRenewRequest,
    ) -> Result<SetAutoRenewResponse, Fault> {
        let (once, party) = asker(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let p = self.own_policy(ctx, party, request.policy_id).await?;
        if request.auto_renew {
            admitted.demand(&[Approval::Approve])?;
            self.give_renewal(ctx, &p).await?;
        } else {
            change!(self, ctx, EndRenewal, "end_renewal", json!({"id": p.id}))?;
            self.retire_policy_mandates(ctx).await?;
        }
        let now = self.own_policy(ctx, party, request.policy_id).await?;
        let answer = SetAutoRenewResponse {
            policy: now.shown()?,
        };
        self.kept(ctx, &once, answer).await
    }

    /// The mandate first at `movement`, then the consent here.
    async fn give_renewal(&self, ctx: &mut Context, p: &Policy) -> Result<(), Fault> {
        let planned = change!(self, ctx, PlanRenewal, "plan_renewal", json!({"id": p.id}))?;
        let mandate = match planned.as_str() {
            "STATE" => return Err(GeneralError::NotAllowed.into()),
            "PENDING" => return Err(SavingsError::ProviderPending.into()),
            id => row(id).ok_or(Fault::Damaged)?,
        };
        let wanted = Mandate {
            id: *mandate.as_bytes(),
            party: p.holder()?,
            source: p.source()?,
            goal: p.id()?,
            most: p.premium()?,
        };
        self.policy_step("mandate", Moment::BeforeSending);
        if !self.outside.put_mandate(&wanted).await? {
            return Err(GeneralError::NotAllowed.into());
        }
        self.policy_step("mandate", Moment::BeforeStoring);
        let args = json!({"id": p.id, "mandate": planned});
        let set = change!(self, ctx, SetRenewal, "set_renewal", args)?;
        if set != "DONE" {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(())
    }

    /// Ends at `movement` every mandate that a policy no longer has.
    pub(crate) async fn retire_policy_mandates(&self, ctx: &mut Context) -> Result<(), Fault> {
        let ending: Vec<Policy> = rows!(ctx, MandatesEnding, ())?;
        for p in ending {
            let id = p
                .mandate_id
                .as_deref()
                .and_then(row)
                .ok_or(Fault::Damaged)?;
            self.policy_step("end_mandate", Moment::BeforeSending);
            self.outside.end_mandate(*id.as_bytes()).await?;
            change!(self, ctx, MandateGone, "mandate_gone", json!({"id": p.id}))?;
        }
        Ok(())
    }

    pub(crate) async fn cancel_policy_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelPolicy>,
        request: CancelPolicyRequest,
    ) -> Result<CancelPolicyResponse, Fault> {
        let (once, party) = asker(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let p = self.own_policy(ctx, party, request.policy_id).await?;
        let asked = change!(self, ctx, AskCancel, "ask_cancel", json!({"id": p.id}))?;
        match asked.as_str() {
            "DONE" => {
                let done = self.send_cancel(ctx, &p).await;
                let done = done.map_err(|_| Fault::Pending(request.policy_id))?;
                if done == Cancellation::Refused {
                    return Err(SavingsError::PolicyNotCancellable.into());
                }
            }
            "AGAIN" => {}
            "PENDING" => return Err(SavingsError::ProviderPending.into()),
            _ => return Err(SavingsError::PolicyNotCancellable.into()),
        }
        self.retire_policy_mandates(ctx).await?;
        let now = self.own_policy(ctx, party, request.policy_id).await?;
        let answer = CancelPolicyResponse {
            policy: now.shown()?,
        };
        self.kept(ctx, &once, answer).await
    }

    async fn send_cancel(&self, ctx: &mut Context, p: &Policy) -> Result<Cancellation, Fault> {
        self.policy_step("cancel", Moment::BeforeSending);
        let today = self.outside.today();
        let done = self.outside.insurance_cancel(p.id()?, today).await?;
        self.policy_step("cancel", Moment::BeforeStoring);
        match done {
            Cancellation::Done => self.end_policy(ctx, p, "active", "cancelled").await?,
            Cancellation::Refused => {
                change!(
                    self,
                    ctx,
                    RefuseCancel,
                    "refuse_cancel",
                    json!({"id": p.id})
                )?;
            }
        }
        Ok(done)
    }

    /// The job of insurance: sales, cancellations, premiums, claims and payments of insurers.
    /// It may run at any time and on every program.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer. A step without a clear answer stays
    /// for the next call.
    pub async fn run_insurance(&self, ctx: &mut Context) -> Result<(), Refusal<SavingsError>> {
        let work = async {
            let mut after = None;
            loop {
                let open: Vec<Policy> = rows!(ctx, PoliciesOpen, (after,))?;
                let Some(last) = open.last() else { break };
                after = row(&last.id);
                for p in &open {
                    match self.follow_policy(ctx, p).await {
                        Ok(()) | Err(Fault::Unanswered) => {}
                        Err(other) => return Err(other),
                    }
                }
            }
            match self.retire_policy_mandates(ctx).await {
                Ok(()) | Err(Fault::Unanswered) => {}
                Err(other) => return Err(other),
            }
            self.follow_claims(ctx).await?;
            self.book_payments(ctx).await
        };
        work.await.map_err(refusal)
    }

    pub(crate) async fn follow_policy(&self, ctx: &mut Context, p: &Policy) -> Result<(), Fault> {
        if p.state == "buying" {
            return self.drive_sale(ctx, p).await;
        }
        if p.state != "active" {
            return Ok(());
        }
        let cover = self.outside.insurance_get(p.id()?).await?;
        let due = p.next_premium_on.as_deref().map(date).transpose()?;
        let ended = match cover.state {
            CoverState::Lapsed => "lapsed",
            CoverState::Cancelled => "cancelled",
            CoverState::Ended => "ended",
            CoverState::Active if p.cancel_asked => {
                return self.send_cancel(ctx, p).await.map(|_| ());
            }
            CoverState::Active => {
                return match due {
                    Some(due) if due <= self.outside.today() => {
                        self.renew(ctx, p, due, &cover).await
                    }
                    None if p.cover_to()? < self.outside.today() => {
                        self.end_policy(ctx, p, "active", "ended").await
                    }
                    _ => Ok(()),
                };
            }
            _ => return Ok(self.outside.tell_staff(p.id()?).await?),
        };
        if let Some(due) = due {
            // A premium that was on its way is taken back.
            let key = Self::premium_transfer(p, due)?.key;
            if self.outside.outcome(&key).await?.is_none() {
                self.outside.release(&key).await?;
                self.close_premium(ctx, p, due, None).await?;
            }
            if ended == "lapsed" {
                self.tell_unpaid(ctx, p, due, cover.covered_until).await?;
            }
        }
        self.end_policy(ctx, p, "active", ended).await
    }

    /// Tells once for a due date that its premium is not paid (`SAV-063`).
    async fn tell_unpaid(
        &self,
        ctx: &mut Context,
        p: &Policy,
        due: Date,
        last: Date,
    ) -> Result<(), Fault> {
        let id: SavingsId = p.id()?;
        let event = SavingsEvent::PremiumFailed(SavingsPremiumFailed {
            party_ids: vec![p.holder()?],
            policy_id: id,
            amount: p.premium()?,
            last_date: business(&last.to_string())?,
        });
        let args = json!({"id": p.id, "due": due.to_string()});
        change_told!(self, ctx, NoteUnpaid, "unpaid", args, id, event)?;
        Ok(())
    }

    /// Paid with what the insurer confirms, or not paid.
    async fn close_premium(
        &self,
        ctx: &mut Context,
        p: &Policy,
        due: Date,
        paid: Option<&Cover>,
    ) -> Result<(), Fault> {
        let args = json!({"id": p.id, "due": due.to_string(), "paid": paid.is_some(),
            "covered_until": paid.map(|c| c.covered_until.to_string()),
            "next": paid.and_then(|c| c.next_premium_on).map(|d| d.to_string())});
        change!(self, ctx, EndPremium, "end_premium", args)?;
        Ok(())
    }

    /// One further premium: only with the consent, reserved first, booked when the insurer
    /// has it.
    async fn renew(
        &self,
        ctx: &mut Context,
        p: &Policy,
        due: Date,
        cover: &Cover,
    ) -> Result<(), Fault> {
        let args = json!({"id": p.id, "due": due.to_string()});
        match change!(self, ctx, ClaimPremium, "claim_premium", args)?.as_str() {
            "CLAIMED" => {}
            "NO" => return self.tell_unpaid(ctx, p, due, cover.covered_until).await,
            _ => return Ok(()),
        }
        let transfer = Self::premium_transfer(p, due)?;
        let booked = self.outside.outcome(&transfer.key).await?;
        if booked.is_none() {
            self.policy_step("reserve", Moment::BeforeSending);
        }
        if matches!(booked, Some(Moved::Refused | Moved::Stopped))
            || (booked.is_none() && !self.outside.reserve(&transfer).await?)
        {
            self.close_premium(ctx, p, due, None).await?;
            return self.tell_unpaid(ctx, p, due, cover.covered_until).await;
        }
        let id = p.id()?;
        self.policy_step("premium", Moment::BeforeSending);
        let asked = self
            .outside
            .insurance_premium(id, due, transfer.amount, &transfer.key);
        let answer = asked.await?;
        self.policy_step("premium", Moment::BeforeStoring);
        match answer.state {
            CoverState::Active if answer.premium == transfer.amount => {}
            CoverState::Refused => {
                self.outside.release(&transfer.key).await?;
                self.close_premium(ctx, p, due, None).await?;
                return self.tell_unpaid(ctx, p, due, cover.covered_until).await;
            }
            _ => return Ok(self.outside.tell_staff(id).await?),
        }
        if booked.is_none() {
            self.policy_step("book", Moment::BeforeSending);
            let moved = self.outside.submit(&transfer).await?;
            self.policy_step("book", Moment::BeforeStoring);
            if matches!(moved, Moved::Refused | Moved::Stopped) {
                return Ok(self.outside.tell_staff(id).await?);
            }
        }
        self.close_premium(ctx, p, due, Some(&answer)).await
    }
}
