// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reminders (PMT-041): once `payment.reminderLead` before the due date and once on the day,
//! and none for a bill that was paid here.

use kit_db::{Cause, Context, Digest};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, PartyId, SavedBillerId};

use crate::check::{due, within};
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::{Outside, Rules};
use crate::queries::{InsertReminder, Looked, StopParty, TakeSaved};
use crate::{PaymentBillDue, PaymentError, PaymentEvent};

const NAME: &str = "payment.Remind";

/// A saved biller to look at.
struct Saved {
    id: String,
    biller: String,
    reference_ref: String,
    hash: Digest,
    party: String,
}

impl<O: Outside> PaymentModule<O> {
    /// Takes `party.statusChanged`: `active` only for the state `active`. Anything else stops
    /// reminders and pauses automatic payments (PMT-048).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn party_status_changed(
        &self,
        ctx: &mut Context,
        party: kit_ids::PartyId,
        active: bool,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let party = party.to_string();
        let party = party.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "payment.PartyStatus",
            "party_status_changed",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("payment.PartyStatus"), |tx| {
            Box::pin(async move {
                tx.run::<StopParty>((party, !active)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// Reads the bills of saved billers with reminders, each once a day, and publishes
    /// `payment.billDue`. A biller that does not answer is asked again at the next call. To
    /// be called by a timer; how many were looked at.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn remind(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        let rules = self.rules();
        let today = rules.today.as_str();
        self.boundaries
            .step_boundary(Boundary::new(NAME, "remind", Moment::BeforeChange));
        let taken = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeSaved>((limit, today)).await?) })
            })
            .await?;
        let count = taken.len();
        for (id, biller, reference_ref, hash, party) in taken {
            // An inactive party gets nothing (PMT-048); without an answer it is asked later.
            if self.outside.active(&party).await.ok() != Some(true) {
                continue;
            }
            let saved = Saved {
                id,
                biller,
                reference_ref,
                hash,
                party,
            };
            match self.look(ctx, &rules, &saved).await {
                Ok(())
                | Err(Fault::Own(PaymentError::ReferenceUnknown | PaymentError::NothingToPay)) => {}
                Err(Fault::Own(_) | Fault::Damaged(_)) => continue,
                Err(fault) => return Err(fault.into()),
            }
            let (id, today) = (saved.id.as_str(), rules.today.as_str());
            self.boundaries
                .step_boundary(Boundary::new(NAME, "remind", Moment::BeforeChange));
            ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<Looked>((id, today)).await?) })
            })
            .await?;
        }
        Ok(count)
    }

    async fn look(&self, ctx: &mut Context, rules: &Rules, saved: &Saved) -> Result<(), Fault> {
        let id = saved.biller.parse().map_err(|_| Fault::Damaged("biller"))?;
        let biller = self.biller_of(ctx, id).await?;
        crate::check::payable(&biller)?;
        if !biller.shown.reads_bill {
            return Ok(());
        }
        let held = self.outside.reference(&saved.reference_ref).await?;
        let whole = held.ok_or(Fault::Damaged("reference"))?;
        let code = biller.external_code.as_str();
        let read = within(rules, self.outside.get_bill(code, &whole)).await?;
        let bill = due(&read, &whole, &biller)?;
        let Some(due_date) = bill.due_date.as_deref() else {
            return Ok(());
        };
        let amount = bill.amount_due;
        let number = bill.bill_no.as_deref();
        let units = amount.minor_units();
        let key = self.bill_key(&saved.biller, saved.hash, number, Some(due_date), units);
        let event = PaymentEvent::BillDue(PaymentBillDue {
            party_id: PartyId::parse(&saved.party).map_err(|_| Fault::Damaged("party"))?,
            saved_biller_id: SavedBillerId::parse(&saved.id)
                .map_err(|_| Fault::Damaged("saved biller"))?,
            amount,
            due_date: BusinessDate::parse(due_date).map_err(|_| Fault::Damaged("date"))?,
        });
        let lead = i32::try_from(rules.reminder_lead_days).map_err(|_| Fault::Damaged("lead"))?;
        let (event, id, today) = (&event, saved.id.as_str(), rules.today.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "look", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let params = (id, key, today, due_date, lead);
                if tx.run::<InsertReminder>(params).await? > 0 {
                    kit_events::write(tx, id, event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
