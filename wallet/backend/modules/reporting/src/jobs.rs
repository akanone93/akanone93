// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Everything that goes on by itself, in one call that a program repeats. A lease lets one
//! instance work at a time; every step is also safe if a lease has passed and two run.

use kit_db::{Cause, Context, RowId};
use kit_ids::{BusinessDate, ReportId};

use crate::cash::CASH;
use crate::model::date;
use crate::queries as q;
use crate::{DATA_SETS, Fault, ReportModule};

/// How long a pass holds its lease.
const PASS_MILLIS: i64 = 600_000;
/// The most runs of one pass.
const MOST_RUNS: usize = 100;

/// What a pass did.
#[derive(Debug, Default)]
pub struct Pass {
    /// Whether this instance held the lease and worked.
    pub ran: bool,
    /// The steps that did not finish. They are done again by a later pass.
    pub faults: Vec<(&'static str, Fault)>,
}

impl Pass {
    fn note<T>(&mut self, step: &'static str, outcome: Result<T, Fault>) {
        if let Err(fault) = outcome {
            self.faults.push((step, fault));
        }
    }
}

impl ReportModule {
    /// Does all that is due: obligations, scheduled runs, waiting runs, notices, reminders,
    /// sending, the night after a closed day and the end of files. A step that fails does not
    /// stop the others.
    ///
    /// # Errors
    /// A database error at the lease.
    pub async fn run_due(&self, context: &mut Context) -> Result<Pass, Fault> {
        let holder = RowId::new(ReportId::new(self.clock(), self.random()).to_bytes());
        let mut pass = Pass::default();
        if !self.lease(context, holder).await? {
            return Ok(pass);
        }
        pass.ran = true;
        let outcome = self.obligations(context).await;
        pass.note("obligations", outcome);
        let outcome = self.schedule(context).await;
        pass.note("schedule", outcome);
        let outcome = self.work_all(context).await;
        pass.note("work", outcome);
        let outcome = self.notify(context, None).await;
        pass.note("notify", outcome);
        let outcome = self.watch(context).await;
        pass.note("watch", outcome);
        let outcome = self.resend(context).await;
        pass.note("resend", outcome);
        let outcome = self.tell_cases(context).await;
        pass.note("tell_cases", outcome);
        let outcome = self.night(context).await;
        pass.note("night", outcome);
        let outcome = self.yearly_statements(context).await;
        pass.note("yearly_statements", outcome);
        let outcome = self.general_ledger(context).await;
        pass.note("general_ledger", outcome);
        let outcome = self.warehouse(context).await;
        pass.note("warehouse", outcome);
        let outcome = self.expire(context).await;
        pass.note("expire", outcome);
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.EndPass"), |tx| {
                Box::pin(async move {
                    tx.run::<q::EndLease>(("pass", holder)).await?;
                    Ok(())
                })
            })
            .await?;
        Ok(pass)
    }

    async fn lease(&self, context: &mut Context, holder: RowId) -> Result<bool, Fault> {
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.TakePass"), |tx| {
                Box::pin(async move {
                    let params = ("pass", now, PASS_MILLIS, holder);
                    Ok(tx.run::<q::TakeLease>(params).await? == 1)
                })
            })
            .await
    }

    async fn work_all(&self, context: &mut Context) -> Result<(), Fault> {
        for _ in 0..MOST_RUNS {
            if self.work(context).await?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Fills and compares every data set for each closed day that the night has not done
    /// (RPT-008).
    async fn night(&self, context: &mut Context) -> Result<(), Fault> {
        let last = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.optional::<q::LastNight>(()).await?) })
            })
            .await?;
        let last = last.and_then(|(day,)| day);
        let last = last.as_deref().map(date).transpose()?;
        for day in self.outside.books.closed_after(last).await? {
            self.night_of(context, day).await?;
        }
        Ok(())
    }

    async fn night_of(&self, context: &mut Context, day: BusinessDate) -> Result<(), Fault> {
        let settings = self.settings();
        let residence = !settings.residence_reports.is_empty();
        let (cash, yearly) = (settings.cash.is_some(), settings.yearly_statement);
        for set in DATA_SETS {
            // Declarations are not totals of an owner, and the report of cash is worked out here:
            // they are filled, never compared.
            let (wanted, compared) = match set.code {
                "tax_residence" => (residence, false),
                CASH => (cash, false),
                "customer_charges" => (yearly, yearly),
                _ => (true, true),
            };
            if set.financial && wanted {
                self.fill(context, set.code, day).await?;
            }
            if compared {
                self.compare(context, set.code, day).await?;
            }
        }
        let day = day.to_string();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Night"), |tx| {
                let day = day.clone();
                Box::pin(async move {
                    tx.run::<q::NightDone>((&day,)).await?;
                    Ok(())
                })
            })
            .await
    }
}
