// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The execution of an approved charge (BUS-084): each payer is told in time, each line goes
//! at most once to the network, and what is not known of it is read again.

use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PartyId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::fault::aside;
use crate::file_head::{Head, head};
use crate::file_run::tell_finished;
use crate::file_upload::hex;
use crate::module::said;
use crate::orders::parsed;
use crate::queries::{
    AnnouncedDebit, BeginDebit, BeginDebits, DebitFiles, DebitResult, DebitWork, EndMandate,
    FinishFile, PutMandate, ScheduleFile,
};
use crate::{BusinessModule, Charge, Collected, DebitOutcome, DebitTerms, Fault};

const FLOW: &str = "business.debits";

/// A mandate that a payer confirmed, as the module of payments says it.
#[derive(Clone)]
pub struct ConfirmedMandate {
    /// Its reference, as the files of the company name it.
    pub reference: String,
    /// Keyed hash of the payer account.
    pub payer_hash: [u8; 32],
    /// Currency of the debits.
    pub currency: Currency,
    /// When the payer signed it.
    pub signed_on: CalendarDate,
    /// The largest amount of one debit, if the payer set one.
    pub largest: Option<i64>,
}

/// One line that is not yet final.
struct Line {
    row: i32,
    target: String,
    amount: i64,
    mandate: String,
    announced: bool,
    sent: bool,
    days_left: i64,
}

fn lines(text: &str) -> Result<Vec<Line>, Fault> {
    let damaged = || Fault::Damaged("debit");
    let all = parsed(text)?;
    let all = all.as_array().ok_or_else(damaged)?.iter();
    all.map(|one| {
        let number = |key| one.get(key).and_then(Value::as_i64).ok_or_else(damaged);
        Ok(Line {
            row: i32::try_from(number("row")?).map_err(|_| damaged())?,
            target: said(one, "target").to_owned(),
            amount: number("amount")?,
            mandate: said(one, "mandate").to_owned(),
            announced: one.get("announced").and_then(Value::as_bool) == Some(true),
            sent: said(one, "state") != "not_sent",
            days_left: number("left")?,
        })
    })
    .collect()
}

/// The charge of a file that the line-by-line work runs on.
struct Run<'a> {
    file: &'a str,
    head: Head,
    organisation: PartyId,
}

impl BusinessModule {
    /// The terms of debits; off, or no answer, refuses.
    pub(crate) async fn debit_terms(&self, organisation: PartyId) -> Result<DebitTerms, Fault> {
        let terms = self.debits.terms(organisation).await.ok().flatten();
        terms.ok_or(Fault::General(GeneralError::FeatureDisabled))
    }

    /// The work of the worker on charges: announces, sends on the day and reads outcomes.
    ///
    /// # Errors
    /// The database. A part that does not answer is asked again at the next run.
    pub async fn run_debits(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "list", Moment::BeforeChange));
        let row = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DebitFiles>((1000,)).await?) })
            })
            .await?;
        let files = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let mut first = None;
        for file in files
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            aside(&mut first, self.debit_file(ctx, file).await)?;
        }
        aside(&mut first, self.watch_debits(ctx).await)?;
        first.map_or(Ok(()), Err)
    }

    /// One charge, as far as it can go now.
    pub(crate) async fn debit_file(&self, ctx: &mut Context, file: &str) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "begin", Moment::BeforeChange));
        let (found, work) = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    // From its day on the approved file is carried out; before it, it waits.
                    if !tx
                        .optional::<BeginDebits>((file,))
                        .await?
                        .is_some_and(|b| b.0)
                    {
                        tx.optional::<ScheduleFile>((file,)).await?;
                    }
                    let found = head(tx, file, None).await?;
                    let row = tx.optional::<DebitWork>((file,)).await?;
                    let work = lines(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                    Ok::<_, Fault>((found, work))
                })
            })
            .await?;
        if !matches!(found.word("state"), "scheduled" | "executing" | "stopped") {
            return Ok(());
        }
        let organisation = found.organisation()?;
        let run = Run {
            file,
            head: found,
            organisation,
        };
        let mut first = None;
        for line in &work {
            let done = if line.sent {
                self.read_debit(ctx, &run, line.row).await
            } else {
                self.advance_debit(ctx, &run, line).await
            };
            aside(&mut first, done)?;
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "finish", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let done = tx.optional::<FinishFile>((file,)).await?;
                tell_finished(tx, file, done.and_then(|d| d.0)).await
            })
        })
        .await?;
        first.map_or(Ok(()), Err)
    }

    /// Announces a line that is still in time, then sends it if its day has come.
    async fn advance_debit(
        &self,
        ctx: &mut Context,
        run: &Run<'_>,
        line: &Line,
    ) -> Result<(), Fault> {
        // Asked again before each sending; no answer is off.
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "terms", Moment::BeforeSending));
        let terms = self.debits.terms(run.organisation).await.ok().flatten();
        let charge = Charge {
            reference: format!("{}.{}", run.file, line.row),
            wallet: run.head.wallet()?,
            payer: line.target.clone(),
            amount: Money::new(run.head.money("total")?.currency(), line.amount),
            mandate: line.mandate.clone(),
            days_left: u16::try_from(line.days_left).unwrap_or_default(),
        };
        let (file, row) = (run.file, line.row);
        let in_time = |t: DebitTerms| line.days_left >= i64::from(t.notice_days);
        if !line.announced && terms.is_some_and(in_time) {
            self.boundaries
                .step_boundary(Boundary::new(FLOW, "announce", Moment::BeforeSending));
            if self
                .debits
                .announce(run.organisation, &charge)
                .await
                .is_err()
            {
                return Ok(());
            }
            self.boundaries
                .step_boundary(Boundary::new(FLOW, "announce", Moment::BeforeChange));
            ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    tx.optional::<AnnouncedDebit>((file, row)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        if line.days_left > 0 {
            return Ok(());
        }
        let notice = terms.map(|t| i32::from(t.notice_days));
        let longest = terms.map(|t| i32::from(t.mandate_days));
        let refund = terms.map(|t| i32::from(t.refund_days));
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "mark", Moment::BeforeChange));
        let marked = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    let row = tx
                        .optional::<BeginDebit>((file, row, notice, longest, refund))
                        .await?;
                    Ok::<_, Fault>(row.ok_or(Fault::Damaged("answer"))?.0)
                })
            })
            .await?;
        match marked.as_str() {
            "SEND" => {}
            "READ" => return self.read_debit(ctx, run, row).await,
            _ => return Ok(()),
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "collect", Moment::BeforeSending));
        match self.debits.collect_debit(run.organisation, &charge).await {
            Ok(Collected::Accepted) => self.record_debit(ctx, file, row, "pending", None).await,
            Ok(Collected::Refused(code)) => {
                self.record_debit(ctx, file, row, "refused", Some(&code))
                    .await
            }
            // Whether it left is not known: it is read by its reference, never sent again.
            Err(_) => Ok(()),
        }
    }

    async fn read_debit(&self, ctx: &mut Context, run: &Run<'_>, row: i32) -> Result<(), Fault> {
        let reference = format!("{}.{row}", run.file);
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "read", Moment::BeforeSending));
        let outcome = self
            .debits
            .debit_outcome(run.organisation, &reference)
            .await;
        match outcome {
            Ok(outcome) => self.apply_outcome(ctx, run.file, row, outcome).await,
            Err(_) => Ok(()),
        }
    }

    /// What the network says of the line that was handed over.
    async fn apply_outcome(
        &self,
        ctx: &mut Context,
        file: &str,
        row: i32,
        outcome: DebitOutcome,
    ) -> Result<(), Fault> {
        match outcome {
            DebitOutcome::Pending => self.record_debit(ctx, file, row, "pending", None).await,
            DebitOutcome::Rejected(code) => {
                self.record_debit(ctx, file, row, "failed", Some(&code))
                    .await
            }
            DebitOutcome::Settled(movement) => self.settle_debit(ctx, file, row, movement).await,
            DebitOutcome::Returned {
                movement,
                units,
                code,
            } => {
                // A return that is heard first: the settlement is recorded, then the return.
                self.settle_debit(ctx, file, row, movement).await?;
                self.return_debit(ctx, file, row, units, &code).await
            }
            DebitOutcome::Unknown => Ok(()),
        }
    }

    /// `payment_network` reports a debit by its reference, also one that came back after the
    /// reserve was freed.
    ///
    /// # Errors
    /// The reference is none of a debit, or the database did not do the work.
    pub async fn debit_reported(
        &self,
        ctx: &mut Context,
        reference: &str,
        outcome: DebitOutcome,
    ) -> Result<(), Fault> {
        let parts = reference.split_once('.');
        let parts = parts.and_then(|(file, row)| Some((file, row.parse::<i32>().ok()?)));
        let (file, row) = parts.ok_or(Fault::invalid("reference"))?;
        self.apply_outcome(ctx, file, row, outcome).await
    }

    async fn record_debit(
        &self,
        ctx: &mut Context,
        file: &str,
        row: i32,
        state: &str,
        code: Option<&str>,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "record", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (file, row, state, code);
                let done = tx.optional::<DebitResult>(params).await?;
                tell_finished(tx, file, done.and_then(|d| d.0)).await
            })
        })
        .await
    }

    /// The payer confirmed a mandate in favour of this company. No operation of `business`
    /// reaches this: only the module of payments calls it.
    ///
    /// # Errors
    /// Debits are off, the company is not active, the mandate is older than the pack allows,
    /// or another one has this reference.
    pub async fn mandate_confirmed(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
        mandate: &ConfirmedMandate,
    ) -> Result<(), Fault> {
        let terms = self.debit_terms(organisation).await?;
        let values = json!({ "reference": mandate.reference,
            "payer_hash": hex(&mandate.payer_hash), "currency": mandate.currency.code(),
            "signed_on": mandate.signed_on.to_string(),
            "max_minor": mandate.largest.map(|units| units.to_string()),
            "source": "confirmed" })
        .to_string();
        let organisation = organisation.to_string();
        let days = i32::from(terms.mandate_days);
        self.boundaries.step_boundary(Boundary::new(
            "business.mandates",
            "put",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.mandates"), |tx| {
            let (organisation, values) = (&organisation, &values);
            Box::pin(async move {
                let params = (&**organisation, &**values, days);
                let row = tx.optional::<PutMandate>(params).await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("OK") => Ok(()),
                    Some("NOT_FOUND") => Err(Fault::not_found()),
                    Some("DIFFERS") => Err(Fault::changed()),
                    Some("INVALID") => Err(Fault::invalid("signed_on")),
                    _ => Err(Fault::Damaged("outcome")),
                }
            })
        })
        .await
    }

    /// A mandate ended: nothing that was not yet sent is collected on it.
    ///
    /// # Errors
    /// The database.
    pub async fn mandate_ended(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
        reference: &str,
    ) -> Result<(), Fault> {
        let organisation = organisation.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.mandates",
            "end",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.mandates"), |tx| {
            let organisation = &organisation;
            Box::pin(async move {
                tx.optional::<EndMandate>((organisation, reference)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
