// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The job that runs schedules (TRF-044 to TRF-049). Each step is stored before the next one
//! is taken: the attempt before movement is asked, the quote before it is submitted. A task
//! that takes over uses the same key, and an outcome that is not known gets no other attempt.

use kit_contract::Halted;
use kit_db::{Cause, Context};
use kit_ids::{CalendarDate, MovementId, QuoteId, ScheduleId};
use kit_money::{Currency, Money};

use crate::fault::{Fault, unbuilt};
use crate::module::TransferModule;
use crate::once::Once;
use crate::payee::Refusal as TransferRefusal;
use crate::ports::{Endpoint, Outside};
use crate::queries::{
    Activate, ClaimRuns, EndRun, Ended, Ending, Finish, MarkRun, OpenRuns, RunMovement, RunQuoted,
    RunRow, ScheduleRow, Waiting,
};
use crate::records::code;
use crate::row::Row;
use crate::run_ports::{LocalNow, MandateStanding, RunAsk, Standing};
use crate::{
    TransferError, TransferEvent, TransferNameResult, TransferScheduleFailed,
    TransferSchedulePaused,
};

const NAME: &str = "transfer.RunSchedules";

/// How an attempt or a run ends.
#[derive(Clone, Copy, Default)]
struct End<'a> {
    state: &'a str,
    reason: Option<&'a str>,
    movement: Option<&'a str>,
    /// Pauses the schedule at once, with this reason.
    pause: Option<&'a str>,
}

fn ended<'a>(state: &'a str, reason: &'a str) -> End<'a> {
    End {
        state,
        reason: Some(reason),
        ..End::default()
    }
}

fn wallet(id: &str) -> Endpoint {
    Endpoint {
        kind: "wallet".to_owned(),
        reference: id.to_owned(),
    }
}

/// The attempt as it is stored.
fn run_ask(row: &Row, number: i32) -> Result<RunAsk, Fault> {
    let currency =
        Currency::parse(row.text("currency")?).map_err(|_| Fault::Damaged("currency"))?;
    Ok(RunAsk {
        party_id: row.text("party")?.to_owned(),
        mandate_id: row.text("mandate_id")?.to_owned(),
        execution: u32::try_from(number).map_err(|_| Fault::Damaged("number"))?,
        source: wallet(row.text("source_wallet_id")?),
        destination: wallet(row.text("target_wallet_id")?),
        amount: Money::new(currency, row.number("amount")?),
    })
}

/// Writes `transfer.scheduleFailed`.
async fn failed(
    tx: &mut kit_db::Tx<'_>,
    id: &str,
    due: &str,
    amount: Money,
    reason: &str,
) -> Result<(), Fault> {
    let event = TransferEvent::ScheduleFailed(TransferScheduleFailed {
        schedule_id: ScheduleId::parse(id).map_err(|_| Fault::Damaged("schedule"))?,
        due_date: CalendarDate::parse(due).map_err(|_| Fault::Damaged("date"))?,
        amount,
        reason_code: code(reason)?,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

impl<O: Outside> TransferModule<O> {
    /// Opens the runs whose date is reached, carries on those in hand and ends what has
    /// ended, at most `page` of each. It may run in several tasks at once.
    ///
    /// # Errors
    /// The first run that could not be carried on; it is taken up again later.
    pub async fn run_schedules(&self, ctx: &mut Context, page: u16) -> Result<(), TransferRefusal> {
        let now = self.outside.local_now();
        self.learn_mandates(ctx, page).await?;
        self.open_runs(ctx, &now, page).await?;
        let mut trouble = None;
        for (id, number) in self.claim(ctx, &now, page).await? {
            if let Err(fault) = Box::pin(self.run_one(ctx, &now, &id, number)).await {
                trouble.get_or_insert(fault);
            }
        }
        let most = i32::from(page);
        ctx.transaction_boxed(Cause::job(NAME), |tx| {
            Box::pin(async move {
                tx.optional::<Finish>((most,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.end_mandates(ctx, page).await?;
        match trouble {
            Some(fault) => Err(fault.into()),
            None => Ok(()),
        }
    }

    /// A schedule starts no run before its mandate is active (TRF-040).
    async fn learn_mandates(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let most = i64::from(page);
        let waiting = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Waiting>((most,))))
            .await?;
        for (id, mandate) in waiting {
            if self.outside.mandate(&mandate).await.ok() == Some(MandateStanding::Active) {
                let (id, mandate) = (id.as_str(), mandate.as_str());
                ctx.transaction_boxed(Cause::job(NAME), |tx| {
                    Box::pin(async move {
                        tx.run::<Activate>((id, mandate)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Tells movement of schedules that have ended.
    pub(crate) async fn end_mandates(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let most = i64::from(page);
        let open = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Ending>((most,))))
            .await?;
        for (id, mandate) in open {
            if self.outside.end_mandate(&mandate).await.is_ok() {
                let id = id.as_str();
                ctx.transaction_boxed(Cause::job(NAME), |tx| {
                    Box::pin(async move {
                        tx.run::<Ended>((id,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    async fn open_runs(&self, ctx: &mut Context, now: &LocalNow, page: u16) -> Result<(), Fault> {
        let closed = self.outside.closed_days(&[&now.date]).join(",");
        let run = i32::try_from(self.rules().run_minute).unwrap_or(0);
        let minute = i32::try_from(now.minute).map_err(|_| Fault::Damaged("time"))?;
        let (today, closed, most) = (now.date.as_str(), closed.as_str(), i32::from(page));
        ctx.transaction_boxed(Cause::job(NAME), |tx| {
            Box::pin(async move {
                let missed = tx
                    .optional::<OpenRuns>((today, minute, run, closed, most))
                    .await?;
                let missed = missed.map_or_else(|| "[]".to_owned(), |(text,)| text);
                let missed: Vec<serde_json::Value> =
                    serde_json::from_str(&missed).map_err(|_| Fault::Damaged("runs"))?;
                for one in missed {
                    let one = Row::read(&one.to_string())?;
                    let amount = one.money("amount")?;
                    failed(
                        tx,
                        one.text("schedule")?,
                        one.text("due")?,
                        amount,
                        "missed",
                    )
                    .await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn claim(
        &self,
        ctx: &mut Context,
        now: &LocalNow,
        page: u16,
    ) -> Result<Vec<(String, i32)>, Fault> {
        let rules = self.rules();
        let retries: Vec<String> = rules
            .retry_minutes
            .iter()
            .flatten()
            .map(ToString::to_string)
            .collect();
        let retries = retries.join(",");
        let lease = i32::try_from(rules.run_lease.as_secs()).unwrap_or(i32::MAX);
        let minute = i32::try_from(now.minute).map_err(|_| Fault::Damaged("time"))?;
        let (today, retries, most) = (now.date.as_str(), retries.as_str(), i32::from(page));
        let taken = ctx
            .transaction_boxed(Cause::job(NAME), |tx| {
                Box::pin(async move {
                    let params = (today, minute, retries, lease, most);
                    let taken = tx.optional::<ClaimRuns>(params).await?;
                    Ok::<_, Fault>(taken)
                })
            })
            .await?;
        let taken = taken.map_or_else(|| "[]".to_owned(), |(text,)| text);
        serde_json::from_str(&taken).map_err(|_| Fault::Damaged("runs"))
    }

    async fn run_row(&self, ctx: &mut Context, id: &str, number: i32) -> Result<Row, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RunRow>((id, number))))
            .await?;
        Row::read(&row.ok_or(Fault::Damaged("run"))?.0)
    }

    async fn run_one(
        &self,
        ctx: &mut Context,
        now: &LocalNow,
        id: &str,
        number: i32,
    ) -> Result<(), Fault> {
        let row = self.run_row(ctx, id, number).await?;
        let state = row.text("state")?;
        if state == "submitted" {
            return self.drive(ctx, now, &row).await;
        }
        let stop = if state == "due" { "skipped" } else { "failed" };
        match row.text("schedule_state")? {
            "active" => {}
            "paused" => return self.close(ctx, &row, ended(stop, "paused")).await,
            _ => return self.close(ctx, &row, ended(stop, "cancelled")).await,
        }
        if row.text("run_date")? != now.date {
            let reason = if state == "due" { "missed" } else { "no_funds" };
            return self.close(ctx, &row, ended(stop, reason)).await;
        }
        let refused = self.cannot_run(ctx, &row).await?;
        let minute = i32::try_from(now.minute).map_err(|_| Fault::Damaged("time"))?;
        let attempt = row.small("attempt")?;
        let marked = ctx
            .transaction_boxed(Cause::job(NAME), |tx| {
                Box::pin(async move {
                    let marked = tx.run::<MarkRun>((id, number, attempt, minute)).await?;
                    Ok::<_, Fault>(marked)
                })
            })
            .await?;
        if marked == 0 {
            return Ok(());
        }
        let row = self.run_row(ctx, id, number).await?;
        match refused {
            Some(reason) => {
                let end = End {
                    pause: Some(reason),
                    ..ended("failed", reason)
                };
                self.close(ctx, &row, end).await
            }
            None => self.drive(ctx, now, &row).await,
        }
    }

    /// Why this schedule must stop before anything is sent (TRF-046). A part that does not
    /// answer is no reason: the run is taken up again.
    async fn cannot_run(
        &self,
        ctx: &mut Context,
        row: &Row,
    ) -> Result<Option<&'static str>, Fault> {
        let mandate = row.text("schedule_mandate")?;
        if self.outside.mandate(mandate).await? == MandateStanding::Ended {
            return Ok(Some("mandate_ended"));
        }
        let (party, payee) = (row.text("party")?, row.text("schedule_payee")?);
        let target = match self.load(ctx, party, payee).await {
            Ok(target) => target,
            Err(Fault::Own(TransferError::PayeeNotUsable)) => {
                return Ok(Some("payee_not_usable"));
            }
            Err(fault) => return Err(fault),
        };
        let held = self
            .schedule_target_of(ctx, party, row.text("schedule_id")?)
            .await?;
        let wallet = target.wallet.as_ref().ok_or_else(unbuilt)?;
        if !wallet.may_receive {
            return Ok(Some("payee_not_usable"));
        }
        if wallet.wallet_id != held {
            return Ok(Some("payee_changed"));
        }
        let number = row.number("number")?.to_be_bytes();
        let attempt = row.number("attempt")?.to_be_bytes();
        let identity = [row.text("schedule_id")?.as_bytes(), &number, &attempt];
        let once = Once::job(&self.keys, NAME, &identity);
        let check = self.name_check(ctx, party, &once, &target, None).await?;
        Ok(match check.result {
            TransferNameResult::Match | TransferNameResult::NotPossible => None,
            _ => Some("name_changed"),
        })
    }

    /// The wallet that the approval of the schedule names.
    async fn schedule_target_of(
        &self,
        ctx: &mut Context,
        party: &str,
        id: &str,
    ) -> Result<String, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<ScheduleRow>((id, Some(party)))))
            .await?;
        let row = Row::read(&row.ok_or(Fault::Damaged("schedule"))?.0)?;
        Ok(row.text("target_wallet_id")?.to_owned())
    }

    /// Carries on a submitted attempt from what is stored.
    async fn drive(&self, ctx: &mut Context, now: &LocalNow, row: &Row) -> Result<(), Fault> {
        let (id, number) = (row.text("schedule_id")?, row.small("number")?);
        let attempt = row.small("attempt")?;
        let ask = run_ask(row, number)?;
        let bytes = (number.to_be_bytes(), attempt.to_be_bytes());
        let parts = [id.as_bytes(), &bytes.0, &bytes.1];
        let key = self.keys.short("run", &parts);
        let quote = if let Some(quote) = row.maybe("quote_id") {
            if let Some(standing) = self.outside.run_standing(quote).await? {
                return self.settle(ctx, now, row, standing).await;
            }
            // After a cancel nothing new may leave: the mandate is ended before the key is
            // used again, and movement then only answers what it already holds.
            if row.text("schedule_state")? == "cancelled" {
                self.outside.end_mandate(&ask.mandate_id).await?;
            }
            quote.to_owned()
        } else {
            // Nothing was submitted yet: a schedule that was paused or cancelled sends nothing.
            if row.text("schedule_state")? != "active" {
                let reason = if row.text("schedule_state")? == "paused" {
                    "paused"
                } else {
                    "cancelled"
                };
                return self.close(ctx, row, ended("failed", reason)).await;
            }
            let quoted = match self.outside.quote_run(key, &ask).await {
                Ok(quoted) => quoted,
                Err(Ok(standing)) => return self.settle(ctx, now, row, standing).await,
                Err(Err(halted)) => return self.halted(ctx, now, row, halted).await,
            };
            if quoted.ask != ask || QuoteId::parse(&quoted.quote_id).is_err() {
                return Err(Fault::Damaged("quote"));
            }
            let quote = quoted.quote_id.as_str();
            let stored = ctx
                .transaction_boxed(Cause::job(NAME), |tx| {
                    Box::pin(async move {
                        let stored = tx.run::<RunQuoted>((id, number, quote, attempt)).await?;
                        Ok::<_, Fault>(stored)
                    })
                })
                .await?;
            if stored == 0 {
                return Ok(());
            }
            quoted.quote_id
        };
        match self.outside.submit_run(key, &ask, &quote).await {
            Ok(standing) => self.settle(ctx, now, row, standing).await,
            Err(halted) => self.halted(ctx, now, row, halted).await,
        }
    }

    /// A refusal ends the attempt; an unknown outcome leaves it as it is (TRF-049).
    async fn halted(
        &self,
        ctx: &mut Context,
        now: &LocalNow,
        row: &Row,
        halted: Halted,
    ) -> Result<(), Fault> {
        match halted {
            Halted::Refused(_) => self.settle(ctx, now, row, Standing::Refused).await,
            Halted::Unknown(unresolved) => Err(Fault::Unknown(unresolved)),
        }
    }

    async fn settle(
        &self,
        ctx: &mut Context,
        now: &LocalNow,
        row: &Row,
        standing: Standing,
    ) -> Result<(), Fault> {
        let movement_of = |id: &str| match MovementId::parse(id) {
            Ok(_) => Ok(()),
            Err(_) => Err(Fault::Damaged("movement")),
        };
        match standing {
            Standing::Completed(movement) => {
                movement_of(&movement)?;
                let end = End {
                    state: "done",
                    movement: Some(&movement),
                    ..End::default()
                };
                self.close(ctx, row, end).await
            }
            Standing::Open(movement) => {
                movement_of(&movement)?;
                let (id, number) = (row.text("schedule_id")?, row.small("number")?);
                let movement = movement.as_str();
                ctx.transaction_boxed(Cause::job(NAME), |tx| {
                    Box::pin(async move {
                        tx.run::<RunMovement>((id, number, movement)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await
            }
            Standing::Unfunded => {
                let tried = i64::from(row.small("attempted_minute")?);
                let later = self.rules().retry_minutes;
                let again = row.text("run_date")? == now.date
                    && row.text("schedule_state")? == "active"
                    && later.iter().flatten().any(|m| i64::from(*m) > tried);
                let state = if again { "waiting_retry" } else { "failed" };
                self.close(ctx, row, ended(state, "no_funds")).await
            }
            Standing::Refused => self.close(ctx, row, ended("failed", "refused")).await,
        }
    }

    /// Ends the run or the attempt with its events, in one transaction.
    async fn close(&self, ctx: &mut Context, row: &Row, end: End<'_>) -> Result<(), Fault> {
        let (id, number) = (row.text("schedule_id")?, row.small("number")?);
        let after = i32::try_from(self.rules().pause_after).unwrap_or(1);
        ctx.transaction_boxed(Cause::job(NAME), |tx| {
            Box::pin(async move {
                let params = (
                    id,
                    number,
                    end.state,
                    end.reason,
                    end.movement,
                    after,
                    end.pause,
                );
                let done = tx.optional::<EndRun>(params).await?;
                let done = Row::read(&done.ok_or(Fault::Damaged("run"))?.0)?;
                // What a person stopped is no failure to tell.
                let reason = end.reason.unwrap_or_default();
                let told = (end.state == "failed" && !matches!(reason, "paused" | "cancelled"))
                    || reason == "missed";
                if !done.flag("changed") || !told {
                    return Ok(());
                }
                let amount = done.money("amount")?;
                failed(tx, id, done.text("due")?, amount, reason).await?;
                if done.flag("paused") {
                    let event = TransferEvent::SchedulePaused(TransferSchedulePaused {
                        schedule_id: ScheduleId::parse(id)
                            .map_err(|_| Fault::Damaged("schedule"))?,
                        reason_code: code(end.pause.unwrap_or("failures"))?,
                    });
                    kit_events::write(tx, id, &event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
