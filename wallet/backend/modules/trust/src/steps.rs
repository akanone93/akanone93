// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of a stop: sent beside each other, recorded one by one, repeated until done.

use core::time::Duration;
use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_db::{At, Cause, Context, RowId};
use kit_ids::SessionId;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, party_of};
use crate::ports::{Ports, StepDone, StepOrder};
use crate::queries::{ClaimDue, ClaimParty, KeepOrder, LockProtection, StepDone as Record};
use crate::view::coded;
use crate::{TrustStep, TrustStopBy, TrustStopReason};

const RUN: &str = "trust.RunStopSteps";
/// How many due steps one run of the sweep takes.
pub(crate) const PAGE: i64 = 50;

/// Which steps are run.
#[derive(Clone, Copy)]
pub(crate) enum Which {
    /// All unfinished steps of one party, at once.
    Party(RowId),
    /// Those whose next attempt is due; what was never tried goes first.
    Due,
}

type Claimed = (RowId, i64, String, At, At, String, String, Option<RowId>);

fn order(claimed: &Claimed, cancel_age: Duration) -> Result<StepOrder, Fault> {
    let (party, no, step, sent, stopped, by, reason, session) = claimed;
    let session = session
        .map(|id| SessionId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("session")));
    let age = i64::try_from(cancel_age.as_millis()).map_err(|_| Fault::Damaged("age"))?;
    let since = stopped.0.unix_millis().saturating_sub(age);
    let step = coded(TrustStep::ALL, TrustStep::code, step)?;
    Ok(StepOrder {
        step,
        party: party_of(*party)?,
        stop_no: u64::try_from(*no).map_err(|_| Fault::Damaged("stop"))?,
        sent_at: sent.0,
        stopped_at: stopped.0,
        by: coded(TrustStopBy::ALL, TrustStopBy::code, by)?,
        reason: coded(TrustStopReason::ALL, TrustStopReason::code, reason)?,
        keep_session: session.transpose()?.filter(|_| step == TrustStep::Sessions),
        cancel_since: kit_ids::Instant::from_unix_millis(since)
            .map_err(|_| Fault::Damaged("time"))?,
    })
}

/// The state that an answer gives a step; an answer that does not fit the step is none.
fn reached(step: TrustStep, answer: &StepDone) -> Option<&'static str> {
    // `exits` is done by a signed order and by nothing else; no other step knows one.
    if (step == TrustStep::Exits) != matches!(answer, StepDone::Ordered(_)) {
        return None;
    }
    match answer {
        StepDone::Done | StepDone::Ordered(_) => Some("done"),
        StepDone::NotNeeded => (step != TrustStep::Payments).then_some("not_needed"),
    }
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn settings(&self) -> Option<crate::Settings> {
        self.ask(self.ports.settings()).await
    }

    /// Sends the steps at the same moment, each with `limit` to answer, and records every answer
    /// as it comes, so that none waits for another.
    pub(crate) async fn run_steps(
        &self,
        ctx: &mut Context,
        which: Which,
        limit: Duration,
    ) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.steps",
            "run_steps 1",
            Moment::BeforeChange,
        ));
        let claimed: Vec<Claimed> = ctx
            .transaction_boxed(Cause::operation(RUN), |tx| {
                Box::pin(async move {
                    let claimed = match which {
                        Which::Party(party) => tx.all::<ClaimParty>((party,)).await?,
                        Which::Due => tx.take::<ClaimDue>((PAGE,)).await?,
                    };
                    Ok::<_, Fault>(claimed)
                })
            })
            .await?;
        if claimed.is_empty() {
            return Ok(0);
        }
        let age = self.settings().await.unwrap_or_default().stop_cancel_age;
        let mut calls = JoinSet::new();
        for claim in &claimed {
            let order = order(claim, age)?;
            let ports = Arc::clone(&self.ports);
            let (party, no, sent) = (claim.0, claim.1, claim.3);
            self.boundaries.step_boundary(Boundary::new(
                "trust.steps",
                "run_steps 2",
                Moment::BeforeSending,
            ));
            calls.spawn(P::beside(async move {
                let answer = timeout(limit, ports.carry_out(&order)).await;
                (party, no, order.step, sent, answer.ok().flatten())
            }));
        }
        while let Some(call) = calls.join_next().await {
            // A call that broke off stays unfinished and is sent again.
            let Ok((party, no, step, sent, Some(answer))) = call else {
                continue;
            };
            self.record(ctx, (party, no, step, sent), &answer).await?;
        }
        Ok(claimed.len())
    }

    async fn record(
        &self,
        ctx: &mut Context,
        (party, no, step, sent): (RowId, i64, TrustStep, At),
        answer: &StepDone,
    ) -> Result<(), Fault> {
        let Some(state) = reached(step, answer) else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "trust.steps",
            "record 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(RUN), |tx| {
            Box::pin(async move {
                tx.lock::<LockProtection>(&[party]).await?;
                tx.run::<Record>((party, no, step.code(), state, sent))
                    .await?;
                if let StepDone::Ordered(order) = answer {
                    let id = RowId::new(order.id.to_bytes());
                    let bytes = order.bytes.as_str().as_bytes();
                    tx.run::<KeepOrder>((party, no, id, bytes)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
