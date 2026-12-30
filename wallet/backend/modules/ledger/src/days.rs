// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The business day: opening the next one, closing the old one, and what is known about days.

use core::time::Duration;

use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::BusinessDate;

use crate::chain::digest;
use crate::page::{Page, read_place};
use crate::queries::{
    CloseDay, ClosingDays, DayView, DaysDown, DaysUp, Now, SettleDay, TotalsOfDays, TurnDay,
};
use crate::source::Source;
use crate::values::{code, count, date, hash, instant, known, money};
use crate::{
    ExportDayResponse, Fault, Ledger, LedgerDay, LedgerDayClosed, LedgerDayOpened, LedgerDayState,
    LedgerEvent, LedgerProofKind, LedgerProofResult, LedgerTotal, ListDaysRequest,
    ListDaysResponse,
};

impl Ledger {
    /// The business day that should be open at this moment, by the clock of the database, the
    /// time zone and `ledger.dayClosingTime`.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn due_day<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
    ) -> Result<BusinessDate, Fault> {
        let (now,) = source
            .into()
            .optional::<Now>(())
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let settings = self.settings();
        settings
            .zone()
            .business_date(instant(now)?, settings.closing())
            .map_err(|_| Fault::Damaged("time of the database"))
    }

    /// Opens the next business day if `due` is later than the open one; the open one becomes
    /// `closing`. Opens one day only, so that no day is left out: call it again, each time in a
    /// transaction of its own, until it answers nothing. Nobody who posts waits for it.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn turn_day(
        &self,
        tx: &mut Tx<'_>,
        due: BusinessDate,
    ) -> Result<Option<BusinessDate>, Fault> {
        let (opened,) = tx
            .optional::<TurnDay>((&due.to_string(),))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let Some(opened) = opened.as_deref().map(date).transpose()? else {
            return Ok(None);
        };
        let event = LedgerDayOpened {
            business_date: opened,
            totals: Vec::new(),
        };
        self.tell(tx, LedgerEvent::DayOpened(event)).await?;
        Ok(Some(opened))
    }

    /// Closes every closing day that can be closed, the oldest first: waits for its journals,
    /// stores balances and totals, runs a full proof and closes it only where that succeeded
    /// (`LED-082`). A day whose proof failed less than `retry_after` ago is left alone. Each
    /// step stands for itself, so a call that was interrupted is simply made again. Answers the
    /// days that were tried and stay closing.
    ///
    /// # Errors
    /// Those of the proof and every `DbError`.
    pub async fn close_days(
        &self,
        ctx: &mut Context,
        retry_after: Duration,
    ) -> Result<Vec<BusinessDate>, Fault> {
        let seconds = i64::try_from(retry_after.as_secs()).unwrap_or(i64::MAX);
        let closing = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ClosingDays>((seconds,)).await?) })
            })
            .await?;
        let mut left = Vec::new();
        for (day, waiting) in closing {
            let day = date(&day)?;
            if !self.settle(ctx, day).await? {
                left.push(day);
                break;
            }
            let number = if let Some(number) = waiting {
                count(number)?
            } else {
                let boundary = Boundary::new("ledger.CloseDays", "store", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(Cause::job("ledger.CloseDay"), |tx| {
                    let kind = LedgerProofKind::Full;
                    Box::pin(self.start_proof(tx, kind, Some(day), Some(day)))
                })
                .await?
            };
            self.check_proof(ctx, number).await?;
            if !self.close(ctx, day).await? {
                left.push(day);
            }
        }
        Ok(left)
    }

    async fn settle(&self, ctx: &mut Context, day: BusinessDate) -> Result<bool, Fault> {
        let boundary = Boundary::new("ledger.Settle", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::job("ledger.SettleDay"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<SettleDay>((&day.to_string(),)).await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("DONE" | "SAME") => Ok(true),
                    Some("NOT_CLOSING") => Ok(false),
                    _ => Err(Fault::Damaged("outcome")),
                }
            })
        })
        .await
    }

    /// Whether the day is closed now. The event is written by the one call that closed it.
    async fn close(&self, ctx: &mut Context, day: BusinessDate) -> Result<bool, Fault> {
        let boundary = Boundary::new("ledger.Close", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::job("ledger.CloseDay"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<CloseDay>((&day.to_string(),)).await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("DONE") => {
                        let totals = self.get_day(&mut *tx, day).await?.totals;
                        let event = LedgerDayClosed {
                            business_date: day,
                            totals,
                        };
                        self.tell(tx, LedgerEvent::DayClosed(event)).await?;
                        Ok(true)
                    }
                    Some("SAME") => Ok(true),
                    Some("NOT_PROVEN") => Ok(false),
                    _ => Err(Fault::Damaged("outcome")),
                }
            })
        })
        .await
    }

    /// One business day. Before it is settled, totals and number are those of the moment.
    ///
    /// # Errors
    /// `NotFound` for a day that was never opened.
    pub async fn get_day<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        day: BusinessDate,
    ) -> Result<LedgerDay, Fault> {
        let mut source = source.into();
        let row = source.optional::<DayView>((&day.to_string(),)).await?;
        let row = row.ok_or(Fault::General(GeneralError::NotFound))?;
        let mut days = with_totals(&mut source, vec![row]).await?;
        days.pop().ok_or(Fault::Damaged("day"))
    }

    /// Business days in the order of their dates.
    ///
    /// # Errors
    /// `InvalidRequest` for a wrong size of a page or a token that did not come from here.
    pub async fn list_days<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &ListDaysRequest,
    ) -> Result<ListDaysResponse, Fault> {
        let page = Page::of(request.page_size, request.order_by)?;
        let after = read_place(
            request.page_token.as_ref(),
            |text| BusinessDate::parse(text).ok(),
            ToString::to_string,
        )?;
        let from = request.from_date.map(|d| d.to_string());
        let to = request.to_date.map(|d| d.to_string());
        let after = after.map(|d| d.to_string());
        let params = (
            from.as_deref(),
            to.as_deref(),
            after.as_deref(),
            page.limit(),
        );
        let mut source = source.into();
        let (now,) = source
            .optional::<Now>(())
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let rows = if page.newest_first {
            source.all::<DaysDown>(params).await?
        } else {
            source.all::<DaysUp>(params).await?
        };
        let (rows, next_page_token) = page.cut(rows, |row| row.0.clone())?;
        Ok(ListDaysResponse {
            days: with_totals(&mut source, rows).await?,
            next_page_token,
            as_of: instant(now)?,
        })
    }

    /// The export of a closed day: its totals ordered by account code and currency, with a
    /// control sum. The same day always gives the same answer (`LED-085`).
    ///
    /// # Errors
    /// `NotFound`, and `InvalidRequest` for a day that is not closed.
    pub async fn export_day<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        day: BusinessDate,
    ) -> Result<ExportDayResponse, Fault> {
        let found = self.get_day(source, day).await?;
        if found.state != LedgerDayState::Closed {
            return Err(Fault::invalid("business_date"));
        }
        let mut lines = vec![format!("plux.ledger.export.v1|{day}")];
        lines.extend(found.totals.iter().map(|total| {
            format!(
                "{}|{}|{}|{}",
                total.code.as_str(),
                total.debit.currency().code(),
                total.debit.minor_units(),
                total.credit.minor_units()
            )
        }));
        let sum = digest(lines.iter().map(String::as_bytes))?;
        Ok(ExportDayResponse {
            business_date: day,
            totals: found.totals,
            control_sum: hash(&sum)?,
        })
    }
}

/// Days as the queries give them, each with its totals, read in one query.
async fn with_totals(
    source: &mut Source<'_, '_>,
    rows: Vec<(String, String, i64, Option<String>)>,
) -> Result<Vec<LedgerDay>, Fault> {
    let dates: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
    let totals = source.all::<TotalsOfDays>((&dates,)).await?;
    rows.iter()
        .map(|(day, state, journals, proof)| {
            let own = totals.iter().filter(|total| total.0 == *day);
            let own = own.map(|(_, account, currency, debit, credit)| {
                Ok(LedgerTotal {
                    code: code(account)?,
                    debit: money(currency, *debit)?,
                    credit: money(currency, *credit)?,
                })
            });
            let proof = proof.as_deref();
            let proof_result = proof.map(|p| known(LedgerProofResult::of(p)));
            Ok(LedgerDay {
                business_date: date(day)?,
                state: known(LedgerDayState::of(state))?,
                totals: own.collect::<Result<_, Fault>>()?,
                journals: count(*journals)?,
                proof_result: proof_result.transpose()?,
            })
        })
        .collect()
}
