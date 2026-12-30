// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading, pausing, resuming and cancelling schedules (TRF-041, TRF-043, TRF-050).

use kit_contract::{Admitted, Caller, DbStore, Declared, Store, Wire};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PayeeId, ScheduleId};
use serde_json::json;

use crate::acting::Touches;
use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::{Once, answer};
use crate::ports::Outside;
use crate::queries::{DueDates, MoveDates, ScheduleRow, ScheduleRows, SetSchedule};
use crate::records::code;
use crate::row::Row;
use crate::{
    CancelScheduleRequest, CancelScheduleResponse, ListSchedulesRequest, ListSchedulesResponse,
    PauseScheduleRequest, PauseScheduleResponse, ResumeScheduleRequest, ResumeScheduleResponse,
    TransferDayRule, TransferError, TransferFrequency, TransferSchedule, TransferScheduleState, op,
};

/// A schedule as it is shown, without its dates.
fn shown(row: &Row) -> Result<TransferSchedule, Fault> {
    let frequency = TransferFrequency::of(row.text("frequency")?);
    let state = TransferScheduleState::of(row.text("state")?);
    Ok(TransferSchedule {
        id: ScheduleId::parse(row.text("id")?).map_err(|_| Fault::Damaged("schedule"))?,
        payee_id: PayeeId::parse(row.text("payee_id")?).map_err(|_| Fault::Damaged("payee"))?,
        amount: row.money("amount")?,
        frequency: frequency.ok_or(Fault::Damaged("frequency"))?,
        state: state.ok_or(Fault::Damaged("state"))?,
        next_date: None,
        next_dates: Vec::new(),
        pause_reason: row.maybe("pause_reason").map(code).transpose()?,
        etag: code(&format!("e{}", row.number("etag")?))?,
    })
}

impl<O: Outside> TransferModule<O> {
    /// The party of a customer or a company, or nothing for staff, who reach any schedule with
    /// the permission and the reason that the operation asks for.
    async fn actor<Op: Declared>(&self, admitted: &Admitted<Op>) -> Result<Option<String>, Fault> {
        if admitted.principal().caller() == Caller::Staff {
            return Ok(None);
        }
        let party = self.party_of(admitted, Touches::default()).await?;
        Ok(Some(party))
    }

    /// The next run dates, moved off closed days (TRF-041, TRF-043).
    pub(crate) async fn dates_after(
        &self,
        ctx: &mut Context,
        id: &str,
        rule: Option<TransferDayRule>,
    ) -> Result<Vec<CalendarDate>, Fault> {
        let count = i32::try_from(self.rules().preview_count).unwrap_or(1);
        let due = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<DueDates>((id, count))))
            .await?;
        let mut due = due.map_or_else(String::new, |(text,)| text);
        if let Some(rule) = rule.filter(|_| !due.is_empty()) {
            let near: Vec<&str> = due.split(',').collect();
            let closed = self.outside.closed_days(&near).join(",");
            let (dates, closed) = (due.as_str(), closed.as_str());
            let moved = ctx
                .read_boxed(|rx| Box::pin(rx.optional::<MoveDates>((dates, rule.code(), closed))))
                .await?;
            due = moved.map_or_else(String::new, |(text,)| text);
        }
        due.split(',')
            .filter(|date| !date.is_empty())
            .map(|date| CalendarDate::parse(date).map_err(|_| Fault::Damaged("date")))
            .collect()
    }

    /// The schedule with its next dates, while it has any.
    async fn view_of(&self, ctx: &mut Context, row: &Row) -> Result<TransferSchedule, Fault> {
        let mut schedule = shown(row)?;
        let rule = TransferDayRule::of(row.text("day_rule")?);
        if matches!(
            schedule.state,
            TransferScheduleState::Active | TransferScheduleState::Paused
        ) {
            let mut dates = self
                .dates_after(ctx, row.text("id")?, rule)
                .await?
                .into_iter();
            schedule.next_date = dates.next();
            schedule.next_dates = dates.collect();
        }
        Ok(schedule)
    }

    pub(crate) async fn schedule_row(
        &self,
        ctx: &mut Context,
        id: &str,
        party: Option<&str>,
    ) -> Result<Row, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<ScheduleRow>((id, party))))
            .await?;
        Row::read(&row.ok_or_else(not_found)?.0)
    }

    pub(crate) async fn schedule_view(
        &self,
        ctx: &mut Context,
        id: &str,
        party: Option<&str>,
    ) -> Result<TransferSchedule, Fault> {
        let row = self.schedule_row(ctx, id, party).await?;
        self.view_of(ctx, &row).await
    }

    pub(crate) async fn list_schedules_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSchedules>,
        request: ListSchedulesRequest,
    ) -> Result<ListSchedulesResponse, Fault> {
        let asked = request.party_id.map(|p| p.to_string());
        let party = match self.actor(admitted).await? {
            Some(own) if asked.as_ref().is_none_or(|p| *p == own) => own,
            Some(_) => return Err(not_found()),
            None => asked.ok_or(invalid("party_id"))?,
        };
        let size = match request.page_size {
            0 => 50,
            size => size.min(100),
        };
        let after = request.page_token.as_ref().map_or("", |t| t.as_str());
        let (party, more) = (party.as_str(), i64::from(size).saturating_add(1));
        let rows = ctx
            .read_boxed(|rx| Box::pin(rx.all::<ScheduleRows>((party, after, more))))
            .await?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let mut schedules = Vec::new();
        for (row,) in rows.iter().take(size) {
            schedules.push(self.view_of(ctx, &Row::read(row)?).await?);
        }
        let next = schedules.last().filter(|_| rows.len() > size);
        let next_page_token = next
            .map(|s| kit_contract::Token::accept(json!(s.id.to_string())))
            .transpose()
            .map_err(|_| Fault::Damaged("page"))?;
        Ok(ListSchedulesResponse {
            schedules,
            next_page_token,
        })
    }

    /// Pauses or resumes under the lock of the schedule.
    async fn set_state(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        party: Option<&str>,
        id: &str,
        state: &str,
    ) -> Result<TransferSchedule, Fault> {
        let now = self.outside.local_now();
        let reason = if party.is_some() { "customer" } else { "staff" };
        let reason = (state == "paused").then_some(reason);
        let passed = i32::from(now.minute >= self.rules().run_minute);
        let set = tx
            .optional::<SetSchedule>((id, party, state, reason, &now.date, passed))
            .await?;
        let set = Row::read(&set.ok_or_else(not_found)?.0)?;
        if !set.flag("found") {
            return Err(not_found());
        }
        if !set.flag("allowed") {
            return Err(TransferError::ScheduleInvalid.into());
        }
        let row = tx.optional::<ScheduleRow>((id, party)).await?;
        shown(&Row::read(&row.ok_or_else(not_found)?.0)?)
    }

    pub(crate) async fn pause_schedule_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PauseSchedule>,
        request: PauseScheduleRequest,
    ) -> Result<PauseScheduleResponse, Fault> {
        let party = self.actor(admitted).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = request.schedule_id.to_string();
        let schedule = self.set_state(tx, party.as_deref(), &id, "paused").await?;
        let response = PauseScheduleResponse { schedule };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    pub(crate) async fn resume_schedule_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResumeSchedule>,
        request: ResumeScheduleRequest,
    ) -> Result<ResumeScheduleResponse, Fault> {
        let party = self.actor(admitted).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = request.schedule_id.to_string();
        let schedule = self.set_state(tx, party.as_deref(), &id, "active").await?;
        let response = ResumeScheduleResponse { schedule };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    /// Cancels, also where one run is already submitted, which is then answered with
    /// `WLT-1821` (TRF-050).
    pub(crate) async fn cancel_schedule_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelSchedule>,
        request: CancelScheduleRequest,
    ) -> Result<CancelScheduleResponse, Fault> {
        let party = self.actor(admitted).await?;
        let id = request.schedule_id.to_string();
        let today = self.outside.local_now().date;
        let (id, party, today) = (id.as_str(), party.as_deref(), today.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.CancelSchedule",
            "cancel_schedule_of",
            Moment::BeforeChange,
        ));
        let set = ctx
            .transaction_boxed(Cause::operation("transfer.CancelSchedule"), |tx| {
                Box::pin(async move {
                    let params = (id, party, "cancelled", None, today, 0);
                    let set = tx.optional::<SetSchedule>(params).await?;
                    Ok::<_, Fault>(set)
                })
            })
            .await?;
        let set = Row::read(&set.ok_or_else(not_found)?.0)?;
        if !set.flag("found") {
            return Err(not_found());
        }
        // The job tells movement again where it does not answer now.
        self.end_mandates(ctx, 100).await?;
        if set.flag("submitted") {
            return Err(TransferError::RunAlreadySent.into());
        }
        let schedule = self.schedule_view(ctx, id, party).await?;
        Ok(CancelScheduleResponse { schedule })
    }
}
