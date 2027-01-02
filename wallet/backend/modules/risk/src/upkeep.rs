// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work beside the decisions: folding, the daily recalculation, reports and notices.
//! Every part may run again and at the same time elsewhere.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment, Round};
use kit_ids::Instant;

use crate::facts::behind;
use crate::fault::{Fault, refusal};
use crate::once::uuid;
use crate::queries::{
    AddNotice, CheckSignals, DueNotices, Feed, OncePerDay, OpenReports, ReportAccepted,
};
use crate::{RiskError, RiskModule};

impl RiskModule {
    /// One run of the background work. The program calls it again and again.
    ///
    /// # Errors
    /// An unavailable database; the next run continues.
    pub async fn keep_up(&self, ctx: &mut Context) -> Result<(), Refusal<RiskError>> {
        let mut round = Round::new();
        round.note(self.watch_feed(ctx).await.map_err(refusal));
        let settings = self.ports.settings();
        let before = self.clock.now().unix_millis();
        let delay = i64::from(settings.fold_delay_seconds).saturating_mul(1_000);
        let before = Instant::from_unix_millis(before.saturating_sub(delay));
        if let Ok(before) = before {
            round.note(self.fold(ctx, before, settings.upkeep_batch).await);
        }
        round.note(self.send_reports(ctx).await.map_err(refusal));
        round.note(self.send_notices(ctx).await.map_err(refusal));
        round.note(self.check_daily(ctx).await.map_err(refusal));
        round.note(self.watch_rules(ctx).await.map_err(refusal));
        round.note(self.screen_due(ctx).await.map_err(refusal));
        round.note(self.rate_due(ctx).await.map_err(refusal));
        round.note(self.monitor(ctx).await.map_err(refusal));
        round.note(self.follow_suspicions(ctx).await.map_err(refusal));
        round.note(self.end_requests(ctx).await.map_err(refusal));
        round.note(self.reject_overdue(ctx).await.map_err(refusal));
        round.note(self.free_due(ctx).await.map_err(refusal));
        round.note(self.tend_cases(ctx).await.map_err(refusal));
        round.note(self.alert_fraud_reports(ctx).await.map_err(refusal));
        round.note(self.tell_register(ctx).await.map_err(refusal));
        round.end()
    }

    /// `RSK-015`: while the events are behind every signal is unknown, and staff learn it.
    async fn watch_feed(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<Feed>(()).await }))
            .await?;
        let (fed, now) = found.ok_or(Fault::Damaged)?;
        if behind(&self.ports.settings(), fed.0, now.0) {
            self.ports.events_behind();
        }
        Ok(())
    }

    /// `RSK-051`: a report stays until the connector has taken it.
    async fn send_reports(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let open = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<OpenReports>((most,)).await }))
            .await?;
        for (id, body) in open {
            if self.ports.report(&body).await {
                self.accepted(ctx, id).await?;
            }
        }
        Ok(())
    }

    async fn accepted(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "risk.upkeep",
            "accepted 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.SendReport"), |tx| {
            Box::pin(async move {
                tx.run::<ReportAccepted>((id,)).await?;
                Ok(())
            })
        })
        .await
    }

    /// `RSK-040`: the owner is told before the end of an entry.
    async fn send_notices(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let due = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<DueNotices>((most,)).await }))
            .await?;
        for (id, owner) in due {
            if self.ports.tell_owner(&owner, &uuid(id)).await {
                self.boundaries.step_boundary(Boundary::new(
                    "risk.upkeep",
                    "send_notices 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("risk.TellOwner"), |tx| {
                    Box::pin(async move {
                        tx.run::<AddNotice>((id,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// `RSK-014`: once a day a sample of signals is calculated again from the entries.
    async fn check_daily(&self, ctx: &mut Context) -> Result<(), Fault> {
        let settings = self.ports.settings();
        let (zone, sample) = (settings.zone_offset_seconds, settings.signal_sample);
        self.boundaries.step_boundary(Boundary::new(
            "risk.upkeep",
            "check_daily 1",
            Moment::BeforeChange,
        ));
        let differ = ctx
            .transaction_boxed(Cause::operation("risk.CheckSignals"), |tx| {
                Box::pin(async move {
                    let first = tx.optional::<OncePerDay>(("signals", zone)).await?;
                    if !first.is_some_and(|r| r.0) {
                        return Ok(0);
                    }
                    let found = tx.optional::<CheckSignals>((sample, zone)).await?;
                    Ok::<_, Fault>(found.map_or(0, |r| r.0))
                })
            })
            .await?;
        if differ > 0 {
            self.ports.signals_differ(differ);
        }
        Ok(())
    }
}
