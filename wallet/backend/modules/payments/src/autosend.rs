// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paying a noticed run on its date (PMT-044 to PMT-047).

use crate::autorun::{NAME, Run, above, attempt_time, close, upcoming};
use crate::biller::Biller;
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::pay::{movement_of, verify};
use crate::ports::{Bill, Outside, QuoteAsk, Quoted, Rules, RunAsk, RunRefusal, RunSent};
use crate::queries::{
    BillState, InsertLookup, InsertPurchase, LockRun, PaidHere, Renotice, RetryRun, RunAnswerIs,
    RunRow, SendRun, TakeRuns, UnfundedQuote,
};
use crate::records::{row, uuid};
use crate::{PaymentBillerState, PaymentError};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_money::Money;

/// Whether the bill of the run is free to be paid; one that was paid here is closed.
async fn bill_free(
    tx: &mut Tx<'_>,
    rules: &Rules,
    run: &Run,
    numbered: bool,
) -> Result<bool, Fault> {
    let params = (run.key, run.party.as_str(), numbered, false, None);
    let found = tx.all::<BillState>(params).await?;
    match found.first().map(|w| w.0.as_str()) {
        Some("free") => Ok(true),
        Some("paid") => {
            close(tx, rules, run.id, &run.saved, "skipped", "paid_otherwise").await?;
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// The lookup and the purchase of one attempt, as the person's own payment stores them.
async fn insert_run(
    tx: &mut Tx<'_>,
    run: &Run,
    bill: &Bill,
    (lookup, purchase): (RowId, RowId),
    biller: &Biller,
    masked: &str,
    (quoted, amount, lifetime): (&Quoted, Money, i64),
) -> Result<(), Fault> {
    let check = (
        lookup,
        run.party.as_str(),
        run.biller.as_str(),
        biller.version,
        run.reference_ref.as_str(),
        run.hash,
        masked,
        None,
        bill.bill_no.as_deref(),
        Some(amount.minor_units()),
        amount.currency().code(),
        bill.due_date.as_deref(),
        lifetime,
    );
    tx.all::<InsertLookup>(check).await?;
    let quote_id = quoted.quote.quote_id.to_string();
    let expires = quoted.quote.expires_at.to_string();
    let params = (
        purchase,
        run.party.as_str(),
        biller.shown.kind.code(),
        run.biller.as_str(),
        None,
        Some(lookup),
        run.reference_ref.as_str(),
        run.hash,
        masked,
        run.key,
        bill.bill_no.is_some(),
        amount.minor_units(),
        quote_id.as_str(),
        expires.as_str(),
        amount.currency().code(),
        None,
    );
    tx.run::<InsertPurchase>(params).await?;
    Ok(())
}
impl<O: Outside> PaymentModule<O> {
    /// Pays the runs whose date is reached and follows those that were sent. To be called by
    /// a timer, also by several at once; how many runs were looked at.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn run_auto_pays(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        let rules = self.rules();
        let today = rules.today.as_str();
        self.boundaries
            .step_boundary(Boundary::new(NAME, "run_auto_pays", Moment::BeforeChange));
        let taken = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeRuns>((limit, today)).await?) })
            })
            .await?;
        for (id,) in &taken {
            let run = self.run_at(ctx, *id).await?;
            let done = match run.state.as_str() {
                "noticed" if run.pay_date.as_str() <= today => {
                    Box::pin(self.pay_run(ctx, &rules, &run)).await
                }
                "submitted" => Box::pin(self.follow_run(ctx, &rules, &run)).await,
                _ => Ok(()),
            };
            match done {
                Ok(()) | Err(Fault::Own(_) | Fault::Damaged(_) | Fault::General(_)) => {}
                Err(fault) => return Err(fault.into()),
            }
        }
        Ok(taken.len())
    }

    async fn run_at(&self, ctx: &mut Context, id: RowId) -> Result<Run, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<RunRow>((id,)).await?) })
            })
            .await?;
        Run::read(id, found.ok_or(Fault::Damaged("run"))?)
    }

    async fn end_run(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        run: &Run,
        state: &'static str,
        reason: &str,
    ) -> Result<(), Fault> {
        let (id, saved) = (run.id, run.saved.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "end_run", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { close(tx, rules, id, saved, state, reason).await })
        })
        .await
    }

    /// Why a noticed run ends without a sending, or whether it has to wait.
    async fn may_pay(&self, rules: &Rules, run: &Run) -> Result<Option<bool>, Fault> {
        let today = rules.today.as_str();
        let time = attempt_time(rules, run.attempt);
        // A day late is not paid any more, and a retry is of the pay date only.
        if run.pay_date.as_str() < today {
            return Ok(Some(false));
        }
        let Some(time) = time else {
            return Ok(Some(false));
        };
        let waits =
            rules.minute_of_day < time || self.outside.active(&run.party).await.ok() != Some(true);
        Ok(waits.then_some(true))
    }

    async fn pay_run(&self, ctx: &mut Context, rules: &Rules, run: &Run) -> Result<(), Fault> {
        if !run.active() {
            let reason = if run.auto[0] == "paused" {
                "paused"
            } else {
                "cancelled"
            };
            return self.end_run(ctx, rules, run, "failed", reason).await;
        }
        match self.may_pay(rules, run).await? {
            Some(true) => return Ok(()),
            Some(false) => {
                let reason = if run.attempt > 0 {
                    "no_funds"
                } else {
                    "missed"
                };
                return self.end_run(ctx, rules, run, "failed", reason).await;
            }
            None => {}
        }
        let biller = self.biller_at(ctx, &run.biller).await?;
        if biller.shown.state == PaymentBillerState::Stopped {
            return self
                .end_run(ctx, rules, run, "failed", "biller_stopped")
                .await;
        }
        if !self.outside.mandate_active(&run.auto[2]).await? {
            return self
                .end_run(ctx, rules, run, "failed", "mandate_ended")
                .await;
        }
        let (whole, bill) = match self.read_bill(rules, &biller, &run.reference_ref).await {
            Ok(read) => read,
            Err(Fault::Own(PaymentError::NothingToPay)) => {
                return self
                    .end_run(ctx, rules, run, "skipped", "paid_otherwise")
                    .await;
            }
            Err(Fault::Own(PaymentError::ReferenceUnknown)) => {
                return self
                    .end_run(ctx, rules, run, "failed", "reference_unknown")
                    .await;
            }
            Err(fault) => return Err(fault),
        };
        self.judge_bill(ctx, rules, run, &biller, (&whole, &bill))
            .await
    }

    /// The bill as it is now, against the notice and the limit.
    async fn judge_bill(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        run: &Run,
        biller: &Biller,
        (whole, bill): (&str, &Bill),
    ) -> Result<(), Fault> {
        let units = bill.amount_due.minor_units();
        let number = bill.bill_no.as_deref();
        let date = bill.due_date.as_deref();
        let key = self.bill_key(&run.biller, run.hash, number, date, units);
        let (bill_key, party) = (run.key, run.party.as_str());
        let paid = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<PaidHere>((bill_key, party)).await?)
                })
            })
            .await?;
        if key != run.key || paid.is_none_or(|(paid,)| paid) {
            return self
                .end_run(ctx, rules, run, "skipped", "paid_otherwise")
                .await;
        }
        if bill.amount_due.currency() != run.amount.currency() || above(units, run.limit()?) {
            return self.end_run(ctx, rules, run, "failed", "above_limit").await;
        }
        // More than was announced is announced again before it is paid.
        if units > run.amount.minor_units() {
            return self.notice_again(ctx, rules, run, bill.amount_due).await;
        }
        let amount = bill.amount_due;
        crate::pay::allowed(biller, amount.currency(), Some(units), amount)?;
        let source = run.source()?;
        if self.own_source(&run.party, &source).await? != amount.currency() {
            return Err(Fault::Damaged("source"));
        }
        self.quote_and_send(ctx, rules, run, biller, (whole, bill))
            .await
    }

    async fn notice_again(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        run: &Run,
        amount: Money,
    ) -> Result<(), Fault> {
        let notice =
            i32::try_from(rules.auto_pay_notice_days).map_err(|_| Fault::Damaged("days"))?;
        let (id, saved, today) = (run.id, run.saved.as_str(), rules.today.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "notice_again", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let params = (id, amount.minor_units(), today, notice);
                let moved = tx.all::<Renotice>(params).await?;
                if let Some((pay_date,)) = moved.first() {
                    upcoming(tx, id, saved, amount, pay_date).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// What movement is asked for in one attempt of a run.
    fn run_ask(&self, run: &Run, biller: &Biller, attempt: i32) -> Result<RunAsk, Fault> {
        let purchase = uuid(self.keys.short("run purchase", &[&run.parts(attempt)]))?;
        Ok(RunAsk {
            party_id: run.party.clone(),
            mandate_id: run.auto[2].clone(),
            execution: u32::try_from(run.number).map_err(|_| Fault::Damaged("number"))?,
            quote: QuoteAsk {
                movement_type: movement_of(biller.shown.kind).0,
                source: run.source()?,
                biller_id: run.biller.clone(),
                target_ref: run.reference_ref.clone(),
                purchase_id: purchase.as_str().to_owned(),
                amount: run.amount,
                tip: None,
                shop: None,
                counter: None,
            },
            order: None,
        })
    }

    async fn quote_and_send(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        run: &Run,
        biller: &Biller,
        (whole, bill): (&str, &Bill),
    ) -> Result<(), Fault> {
        let attempt = run.attempt.saturating_add(1);
        let mut ask = self.run_ask(run, biller, attempt)?;
        ask.quote.amount = bill.amount_due;
        let key = self.keys.short("run quote", &[&run.parts(attempt)]);
        let quoted = match self.outside.quote_run(key, &ask).await {
            Ok(quoted) => quoted,
            Err(RunRefusal::NoAnswer) => return Ok(()),
            Err(RunRefusal::Refused) => {
                return self.end_run(ctx, rules, run, "failed", "refused").await;
            }
            Err(RunRefusal::Unfunded) => return self.unfunded(ctx, rules, run).await,
            Err(RunRefusal::Stopped) => {
                return self.end_run(ctx, rules, run, "failed", "stopped").await;
            }
        };
        verify(&quoted, &ask.quote)?;
        // Nobody sees this quote: with its charges it stays within what the person confirmed.
        if above(quoted.quote.total.minor_units(), run.limit()?) {
            return self.end_run(ctx, rules, run, "failed", "above_limit").await;
        }
        if !self
            .hold_run(ctx, rules, run, &ask, &quoted, whole, bill)
            .await?
        {
            return Ok(());
        }
        let quote = quoted.quote.quote_id.to_string();
        self.send_run(ctx, run, attempt, &ask, &quote).await?;
        // Only what movement holds by now is taken over; a next pass follows the run.
        self.settle_quote(ctx, &quote).await
    }

    /// Refused for funds before anything was held: an attempt was made.
    async fn unfunded(&self, ctx: &mut Context, rules: &Rules, run: &Run) -> Result<(), Fault> {
        let (id, saved, attempt) = (run.id, run.saved.as_str(), run.attempt);
        let left = attempt_time(rules, attempt.saturating_add(1)).is_some();
        self.boundaries
            .step_boundary(Boundary::new(NAME, "unfunded", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let made = tx.run::<UnfundedQuote>((id, attempt)).await?;
                if made == 1 && !left {
                    close(tx, rules, id, saved, "failed", "no_funds").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The purchase of this attempt, in one transaction with the step to `submitted`. False
    /// where the run is not to be sent now: skipped, paused, taken by another worker, or the
    /// bill is in payment or paid.
    #[expect(clippy::too_many_arguments, reason = "one attempt of one run")]
    async fn hold_run(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        run: &Run,
        ask: &RunAsk,
        quoted: &Quoted,
        whole: &str,
        bill: &Bill,
    ) -> Result<bool, Fault> {
        let biller = self.biller_at(ctx, &run.biller).await?;
        let parts: [&[u8]; 1] = [ask.quote.purchase_id.as_bytes()];
        let lookup = row(uuid(self.keys.short("run lookup", &parts))?.as_str())?;
        let purchase = row(&ask.quote.purchase_id)?;
        let lifetime = i64::try_from(rules.bill_lifetime.as_secs()).unwrap_or(0);
        let masked = crate::fields::mask(whole.rsplit('=').next().unwrap_or_default());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "hold_run", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            let (masked, biller) = (masked.as_str(), &biller);
            Box::pin(async move {
                let locked = tx.all::<LockRun>((run.id, run.attempt)).await?;
                if !locked.first().is_some_and(|(open,)| *open) {
                    return Ok(false);
                }
                if !bill_free(tx, rules, run, bill.bill_no.is_some()).await? {
                    return Ok(false);
                }
                let ids = (lookup, purchase);
                let quote = (quoted, ask.quote.amount, lifetime);
                insert_run(tx, run, bill, ids, biller, masked, quote).await?;
                if tx.run::<SendRun>((run.id, purchase)).await? != 1 {
                    return Err(Fault::Damaged("run"));
                }
                Ok::<_, Fault>(true)
            })
        })
        .await
    }

    /// Sends the attempt and keeps a refusal of movement.
    async fn send_run(
        &self,
        ctx: &mut Context,
        run: &Run,
        attempt: i32,
        ask: &RunAsk,
        quote: &str,
    ) -> Result<(), Fault> {
        let key = self.keys.short("run send", &[&run.parts(attempt)]);
        let answer = match self.outside.submit_run(key, ask, quote).await {
            RunSent::Unfunded => "unfunded",
            RunSent::Refused => "refused",
            RunSent::Stopped => "stopped",
            RunSent::Taken | RunSent::Unknown => return Ok(()),
        };
        let id = run.id;
        self.boundaries
            .step_boundary(Boundary::new(NAME, "send_run", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<RunAnswerIs>((id, answer)).await?) })
        })
        .await?;
        Ok(())
    }

    /// Follows the purchase of a sent run. While its outcome is open nothing else is tried
    /// (PMT-047).
    async fn follow_run(&self, ctx: &mut Context, rules: &Rules, run: &Run) -> Result<(), Fault> {
        let [state, quote, ..] = run.purchase.as_slice() else {
            return Err(Fault::Damaged("purchase"));
        };
        if state == "prepared" || state == "submitted" {
            self.settle_quote(ctx, quote).await?;
        }
        let run = self.run_at(ctx, run.id).await?;
        let state = run.purchase.first().map(String::as_str);
        let unfunded = run.answer.as_deref() == Some("unfunded");
        match state {
            Some("succeeded") => self.end_run(ctx, rules, &run, "paid", "paid").await,
            Some("failed" | "abandoned") if unfunded => self.retry(ctx, rules, &run).await,
            Some(word @ ("failed" | "abandoned")) => {
                let cause = run.purchase.get(2).map_or("not_sent", String::as_str);
                let reason = if word == "failed" { cause } else { "not_sent" };
                let reason = run.answer.as_deref().unwrap_or(reason);
                self.end_run(ctx, rules, &run, "failed", reason).await
            }
            Some("prepared") if run.answer.is_none() => self.send_again(ctx, rules, &run).await,
            _ => Ok(()),
        }
    }

    async fn retry(&self, ctx: &mut Context, rules: &Rules, run: &Run) -> Result<(), Fault> {
        let left = attempt_time(rules, run.attempt).is_some() && run.pay_date == rules.today;
        if !left {
            return self.end_run(ctx, rules, run, "failed", "no_funds").await;
        }
        let id = run.id;
        self.boundaries
            .step_boundary(Boundary::new(NAME, "retry", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<RetryRun>((id,)).await?) })
        })
        .await?;
        Ok(())
    }

    /// An attempt that was held and of which movement knows nothing is sent with its key
    /// again, on its day and while the set-up runs.
    async fn send_again(&self, ctx: &mut Context, rules: &Rules, run: &Run) -> Result<(), Fault> {
        let may = run.active()
            && run.pay_date == rules.today
            && self.outside.active(&run.party).await.ok() == Some(true);
        if !may {
            return Ok(());
        }
        let biller = self.biller_at(ctx, &run.biller).await?;
        if biller.shown.state == PaymentBillerState::Stopped {
            return Ok(());
        }
        let ask = self.run_ask(run, &biller, run.attempt)?;
        let Some(quote) = run.purchase.get(1) else {
            return Err(Fault::Damaged("purchase"));
        };
        self.send_run(ctx, run, run.attempt, &ask, quote).await
    }
}
