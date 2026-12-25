// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The claim of a key around a change with steps outside, and the sweep.

use kit_contract::Wire;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::module::TrustModule;
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::DueLifts;
use crate::steps::{PAGE, Which};

/// How many rows of each kind one run takes up.
pub(crate) const PAGE_SIZE: i64 = 50;

/// A run of the sweep that could not do all of its work; the rest is done by the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepFailed;

impl core::fmt::Display for SweepFailed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the sweep of the emergency stops failed")
    }
}

impl core::error::Error for SweepFailed {}

impl<P: Ports> TrustModule<P> {
    /// Takes the key before the work begins; the first answer where there is one.
    pub(crate) async fn claim<A: Wire + Send>(
        &self,
        ctx: &mut Context,
        once: &Once,
        operation: &'static str,
    ) -> Result<Option<A>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.sweep",
            "claim 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move { once.first(tx).await })
        })
        .await
    }

    /// Keeps the answer of the work, or frees the key after a refusal.
    pub(crate) async fn finish<A: Wire + Send + Sync>(
        &self,
        ctx: &mut Context,
        once: &Once,
        operation: &'static str,
        done: Result<A, Fault>,
    ) -> Result<A, Fault> {
        let answer = done.as_ref().ok();
        self.boundaries.step_boundary(Boundary::new(
            "trust.sweep",
            "finish 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                match answer {
                    Some(answer) => once.keep(tx, answer).await,
                    None => once.release(tx).await,
                }
            })
        })
        .await?;
        done
    }

    /// Runs what is due: unfinished steps of stops and lifts whose time has come. What was never
    /// tried goes first. Returns how much was taken up.
    ///
    /// # Errors
    /// [`SweepFailed`] if a part of the work failed; the next run repeats it.
    pub async fn resume(&self, ctx: &mut Context) -> Result<usize, SweepFailed> {
        let steps = self.run_steps(ctx, Which::Due, self.timing.step).await;
        let ended = self.run_report_ends(ctx).await;
        let reports = self.run_report_steps(ctx, None, self.timing.step).await;
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let due = rx.all::<DueLifts>((PAGE,)).await;
                    due.map_err(Fault::from)
                })
            })
            .await
            .map_err(|_| SweepFailed)?;
        let mut failed = steps.is_err() || reports.is_err() || ended.is_err();
        for (party,) in &due {
            failed |= self.run_lift(ctx, *party).await.is_err();
        }
        let protections = self.run_protections(ctx).await;
        failed |= protections.is_err();
        failed |= self.watch_warnings(ctx).await.is_err();
        let taken = steps
            .unwrap_or(0)
            .saturating_add(due.len())
            .saturating_add(reports.unwrap_or(0))
            .saturating_add(ended.unwrap_or(0))
            .saturating_add(protections.unwrap_or(0));
        (!failed).then_some(taken).ok_or(SweepFailed)
    }
}
