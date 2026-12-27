// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out automatic payment (PMT-043 to PMT-047). A run is noticed first and paid on
//! its date through a purchase, so that the guards of one payment per bill count. Every step
//! can be repeated: keys and IDs come from run and attempt.

use kit_contract::Wire;
use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_ids::{BillerId, CalendarDate, SavedBillerId};
use kit_money::Money;
use serde_json::json;

use crate::biller::Biller;
use crate::check::{due, stored, within};
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::pay::{movement_of, verify};
use crate::ports::{Bill, Outside, QuoteAsk, Quoted, Rules, RunAsk, RunRefusal, RunSent};
use crate::queries::{
    AutoLooked, BillState, CloseRun, InsertLookup, InsertPurchase, InsertRun, LockRun, PaidHere,
    Renotice, RetryRun, RunAnswerIs, RunRow, SendRun, TakeAutos, TakeRuns, UnfundedQuote,
};
use crate::records::{code, row, uuid};
use crate::{
    PaymentAutoPayFailed, PaymentAutoPayUpcoming, PaymentBillerState, PaymentError, PaymentEvent,
    PaymentSource,
};

const NAME: &str = "payment.AutoPay";

/// A set-up whose bill is looked at.
struct Auto {
    id: RowId,
    saved: String,
    party: String,
    biller: String,
    reference_ref: String,
    hash: Digest,
    limit: i64,
    currency: String,
}

/// A run as it is stored, with its set-up and the purchase of its last attempt.
struct Run {
    id: RowId,
    state: String,
    number: i32,
    key: Digest,
    amount: Money,
    pay_date: String,
    attempt: i32,
    answer: Option<String>,
    saved: String,
    party: String,
    biller: String,
    reference_ref: String,
    hash: Digest,
    /// State, source, mandate and limit of the set-up.
    auto: [String; 4],
    /// State, quote and end of the purchase.
    purchase: Vec<String>,
    source_kind: String,
}

impl Run {
    fn read(id: RowId, found: <RunRow as kit_db::Query>::Row) -> Result<Self, Fault> {
        let damaged = || Fault::Damaged("run");
        let (state, _, number, key, amount, currency, pay_date, attempt, answer, saved, ..) =
            found.clone();
        let (.., party, biller, reference_ref, hash, auto, purchase) = found;
        let mut auto = auto.split(' ').map(str::to_owned);
        let mut next = || auto.next().ok_or_else(damaged);
        let (auto_state, source_kind, source) = (next()?, next()?, next()?);
        let (mandate, limit) = (next()?, next()?);
        Ok(Self {
            id,
            state,
            number,
            key,
            amount: stored(&currency, amount)?,
            pay_date,
            attempt,
            answer,
            saved,
            party,
            biller,
            reference_ref,
            hash,
            auto: [auto_state, source, mandate, limit],
            purchase: purchase.split(' ').map(str::to_owned).collect(),
            source_kind,
        })
    }

    fn source(&self) -> Result<PaymentSource, Fault> {
        let name = if self.source_kind == "wallet" {
            "walletId"
        } else {
            "accountId"
        };
        let mut value = serde_json::Map::new();
        value.insert(name.to_owned(), json!(self.auto[1]));
        PaymentSource::accept(value.into()).map_err(|_| Fault::Damaged("source"))
    }

    fn active(&self) -> bool {
        self.auto[0] == "active"
    }

    fn limit(&self) -> Result<i64, Fault> {
        self.auto[3].parse().map_err(|_| Fault::Damaged("limit"))
    }

    /// The key of one attempt, for one use.
    fn parts(&self, attempt: i32) -> Vec<u8> {
        [self.id.as_bytes().as_slice(), &attempt.to_be_bytes()].concat()
    }
}

/// The time at which the next attempt may be made, if one is left.
fn attempt_time(rules: &Rules, attempts: i32) -> Option<u32> {
    let Ok(made) = usize::try_from(attempts) else {
        return None;
    };
    match made.checked_sub(1) {
        None => Some(rules.auto_pay_minute),
        Some(retry) => rules.auto_pay_retry_minutes.get(retry).copied(),
    }
}

fn pause_after(rules: &Rules) -> Result<i32, Fault> {
    i32::try_from(rules.auto_pay_pause_after).map_err(|_| Fault::Damaged("setting"))
}

fn run_id(id: RowId) -> Result<kit_contract::UuidText, Fault> {
    uuid(*id.as_bytes())
}

/// Ends a run, with its event where it did not pay.
async fn close(
    tx: &mut Tx<'_>,
    rules: &Rules,
    id: RowId,
    saved: &str,
    state: &str,
    reason: &str,
) -> Result<(), Fault> {
    let params = (id, state, reason, pause_after(rules)?);
    let closed = tx.all::<CloseRun>(params).await?;
    if state == "failed" && closed.first().is_some_and(|(done,)| *done) {
        let event = PaymentEvent::AutoPayFailed(PaymentAutoPayFailed {
            run_id: run_id(id)?,
            saved_biller_id: SavedBillerId::parse(saved).map_err(|_| Fault::Damaged("saved"))?,
            reason_code: code(reason)?,
        });
        kit_events::write(tx, run_id(id)?.as_str(), &event).await?;
    }
    Ok(())
}

async fn upcoming(
    tx: &mut Tx<'_>,
    id: RowId,
    saved: &str,
    amount: Money,
    pay_date: &str,
) -> Result<(), Fault> {
    let event = PaymentEvent::AutoPayUpcoming(PaymentAutoPayUpcoming {
        run_id: run_id(id)?,
        saved_biller_id: SavedBillerId::parse(saved).map_err(|_| Fault::Damaged("saved"))?,
        amount,
        pay_date: CalendarDate::parse(pay_date).map_err(|_| Fault::Damaged("date"))?,
    });
    kit_events::write(tx, run_id(id)?.as_str(), &event).await?;
    Ok(())
}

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
    );
    tx.run::<InsertPurchase>(params).await?;
    Ok(())
}

impl<O: Outside> PaymentModule<O> {
    /// Looks at the bills of active set-ups, each once a day, and announces the payment
    /// `payment.autoPayNotice` before its date (PMT-043). To be called by a timer; how many
    /// set-ups were looked at.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn notice_bills(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        let rules = self.rules();
        let today = rules.today.as_str();
        let taken = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeAutos>((limit, today)).await?) })
            })
            .await?;
        let count = taken.len();
        for (id, saved, party, biller, reference_ref, hash, limit, currency) in taken {
            let auto = Auto {
                id,
                saved,
                party,
                biller,
                reference_ref,
                hash,
                limit,
                currency,
            };
            if self.outside.active(&auto.party).await.ok() != Some(true) {
                continue;
            }
            match self.notice(ctx, &rules, &auto).await {
                Ok(true) => {}
                Ok(false) | Err(Fault::Own(_) | Fault::Damaged(_)) => continue,
                Err(fault) => return Err(fault.into()),
            }
            ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<AutoLooked>((id, today)).await?) })
            })
            .await?;
        }
        Ok(count)
    }

    async fn read_bill(
        &self,
        rules: &Rules,
        biller: &Biller,
        reference_ref: &str,
    ) -> Result<(String, Bill), Fault> {
        let held = self.outside.reference(reference_ref).await?;
        let whole = held.ok_or(Fault::Damaged("reference"))?;
        let external = biller.external_code.as_str();
        let read = within(rules, self.outside.get_bill(external, &whole)).await?;
        let bill = due(&read, &whole, biller)?;
        Ok((whole, bill))
    }

    async fn biller_at(&self, ctx: &mut Context, id: &str) -> Result<Biller, Fault> {
        let id: BillerId = id.parse().map_err(|_| Fault::Damaged("biller"))?;
        self.biller_of(ctx, id).await
    }

    /// Whether the set-up is done for today.
    async fn notice(&self, ctx: &mut Context, rules: &Rules, auto: &Auto) -> Result<bool, Fault> {
        let biller = self.biller_at(ctx, &auto.biller).await?;
        if biller.shown.state == PaymentBillerState::Stopped || !biller.shown.reads_bill {
            return Ok(false);
        }
        let bill = match self.read_bill(rules, &biller, &auto.reference_ref).await {
            Ok((_, bill)) => bill,
            Err(Fault::Own(PaymentError::NothingToPay | PaymentError::ReferenceUnknown)) => {
                return Ok(true);
            }
            Err(fault) => return Err(fault),
        };
        let amount = bill.amount_due;
        if amount.currency().code() != auto.currency {
            return Ok(false);
        }
        let number = bill.bill_no.as_deref();
        let units = amount.minor_units();
        let date = bill.due_date.as_deref();
        let key = self.bill_key(&auto.biller, auto.hash, number, date, units);
        let parts: [&[u8]; 2] = [auto.id.as_bytes(), key.as_bytes()];
        let id = row(uuid(self.keys.short("auto run", &parts))?.as_str())?;
        let notice =
            i32::try_from(rules.auto_pay_notice_days).map_err(|_| Fault::Damaged("days"))?;
        let (today, above) = (rules.today.as_str(), units > auto.limit);
        let (auto_id, saved) = (auto.id, auto.saved.as_str());
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let params = (id, auto_id, key, units, today, date, notice);
                let made = tx.all::<InsertRun>(params).await?;
                let Some((pay_date,)) = made.into_iter().next() else {
                    return Ok(true);
                };
                if above {
                    close(tx, rules, id, saved, "failed", "above_limit").await?;
                } else {
                    upcoming(tx, id, saved, amount, &pay_date).await?;
                }
                Ok::<_, Fault>(true)
            })
        })
        .await
    }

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
        if bill.amount_due.currency() != run.amount.currency() || units > run.limit()? {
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
            },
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
        };
        verify(&quoted, &ask.quote)?;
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
            RunSent::Taken | RunSent::Unknown => return Ok(()),
        };
        let id = run.id;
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
