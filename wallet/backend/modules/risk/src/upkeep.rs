// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work beside the decisions: folding, the daily recalculation, reports and notices.
//! Every part may run again and at the same time elsewhere.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::fault::{Fault, refusal};
use crate::once::uuid;
use crate::queries::{
    AddNotice, CheckSignals, DueNotices, OncePerDay, OpenReports, ReportAccepted,
};
use crate::{RiskError, RiskModule};

impl RiskModule {
    /// One run of the background work. The program calls it again and again.
    ///
    /// # Errors
    /// An unavailable database; the next run continues.
    pub async fn keep_up(&self, ctx: &mut Context) -> Result<(), Refusal<RiskError>> {
        let settings = self.ports.settings();
        let before = self.clock.now().unix_millis();
        let delay = i64::from(settings.fold_delay_seconds).saturating_mul(1_000);
        let before = Instant::from_unix_millis(before.saturating_sub(delay));
        if let Ok(before) = before {
            self.fold(ctx, before, settings.upkeep_batch).await?;
        }
        self.send_reports(ctx).await.map_err(refusal)?;
        self.send_notices(ctx).await.map_err(refusal)?;
        self.check_daily(ctx).await.map_err(refusal)?;
        self.watch_rules(ctx).await.map_err(refusal)?;
        self.screen_due(ctx).await.map_err(refusal)?;
        self.rate_due(ctx).await.map_err(refusal)?;
        self.monitor(ctx).await.map_err(refusal)?;
        self.follow_suspicions(ctx).await.map_err(refusal)?;
        self.end_requests(ctx).await.map_err(refusal)?;
        self.reject_overdue(ctx).await.map_err(refusal)?;
        self.free_due(ctx).await.map_err(refusal)?;
        self.tend_cases(ctx).await.map_err(refusal)?;
        self.alert_fraud_reports(ctx).await.map_err(refusal)?;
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
