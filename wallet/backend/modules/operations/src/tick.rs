// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module does of itself: claims and deadlines, calls that got no answer, and the
//! way of the chain to the watch. It calls an owner only under a pass that a request gave
//! it (`OPS-001`).

use std::sync::PoisonError;
use std::time::Duration;

use kit_contract::{Principal, Refusal};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment, Round};
use kit_jobs::{Step, Stopping, repeat_until};

use crate::OpsError;
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::OpsModule;
use crate::peers::{ActFault, ActionCall, Peers};
use crate::ports::Record;
use crate::queries::{MarkDelivered, Unanswered, Undelivered};
use crate::view::uuid;

/// The pause between two rounds.
const APPROVE: &str = "ops.ApproveAction";
const PAUSE: Duration = Duration::from_secs(1);
/// How long an entry may wait for the watch before it is told (`OPS-074`).
const LATE_SECONDS: i64 = 60;
/// The most calls that wait in memory; more are left to the persons.
const WAITING: usize = 1_000;

/// A call that got no answer.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Pending {
    Action(RowId),
    Adjustment(RowId),
    Bulk(RowId),
}

impl<P: Peers> OpsModule<P> {
    pub(crate) fn later(&self, principal: &Principal, what: Pending) {
        let mut waiting = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.len() < WAITING {
            waiting.push((principal.clone(), what));
        }
    }

    /// One round of the own work. The program runs it again and again; several may run.
    ///
    /// # Errors
    ///
    /// The database or the watch did not answer; what was not done is done next time.
    pub async fn tick(&self, context: &mut Context) -> Result<(), Refusal<OpsError>> {
        let mut round = Round::new();
        round.note(self.sweep(context).await);
        round.note(self.ask_pending(context).await.map_err(refusal));
        round.note(self.tell_unanswered(context).await.map_err(refusal));
        round.note(self.expire_adjustments(context).await.map_err(refusal));
        round.note(self.end_exports(context).await.map_err(refusal));
        round.note(self.tell_unsigned(context).await.map_err(refusal));
        round.note(self.deliver(context).await.map_err(refusal));
        round.end()
    }

    /// Runs [`Self::tick`] until told to stop. `trouble` is told of a round that failed.
    pub async fn run(
        &self,
        stopping: Stopping,
        context: impl Fn() -> Context,
        trouble: impl Fn(&Refusal<OpsError>),
    ) {
        let context = &context;
        let trouble = &trouble;
        repeat_until(stopping, PAUSE, || async move {
            if let Err(fault) = self.tick(&mut context()).await {
                trouble(&fault);
            }
            Step::Idle
        })
        .await;
    }

    async fn ask_pending(&self, context: &mut Context) -> Result<(), Fault> {
        let waiting = {
            let mut waiting = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *waiting)
        };
        for (principal, what) in waiting {
            let done = match what {
                Pending::Action(id) => self.ask_again(context, &principal, id).await,
                Pending::Adjustment(id) => self.post_again(context, &principal, id).await,
                Pending::Bulk(id) => self.bulk_apply(context, &principal, id).await,
            };
            if !matches!(done, Ok(true)) {
                self.later(&principal, what);
            }
        }
        Ok(())
    }

    async fn tell_unanswered(&self, context: &mut Context) -> Result<(), Fault> {
        let found = context
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<Unanswered>((LATE_SECONDS,)).await?) },
                )
            })
            .await?;
        for (id,) in found {
            let id = crate::view::uuid(*id.as_bytes())?;
            self.peers.raise("ops.actionUnanswered", id.as_str());
        }
        Ok(())
    }

    /// Sends what the watch does not have yet, in order, and notes how far it came.
    async fn deliver(&self, context: &mut Context) -> Result<(), Fault> {
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Undelivered>(()).await?) })
            })
            .await?;
        let Some(&(_, _, _, oldest)) = rows.first() else {
            return Ok(());
        };
        let records: Vec<Record> = rows
            .iter()
            .map(|(seq, hash, bytes, _)| {
                Ok(Record {
                    seq: u64::try_from(*seq).map_err(|_| DAMAGED)?,
                    hash: hash.clone(),
                    bytes: bytes.clone().into_bytes(),
                })
            })
            .collect::<Result<_, Fault>>()?;
        if let Err(down) = self.peers.store(&records).await {
            if oldest >= LATE_SECONDS {
                self.peers.raise("ops.auditUndelivered", "audit");
            }
            return Err(down.into());
        }
        let last = rows.last().map(|row| row.0).ok_or(DAMAGED)?;
        let boundary = Boundary::new("ops.Deliver", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::job("ops.Deliver"), |tx| {
                Box::pin(async move {
                    tx.run::<MarkDelivered>((last,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await
    }
}

impl<P: Peers> OpsModule<P> {
    /// Asks the owner once more about an action that got no answer, under the same key and
    /// pass. `true` when nothing is left to do.
    pub(crate) async fn ask_again(
        &self,
        context: &mut Context,
        principal: &Principal,
        id: RowId,
    ) -> Result<bool, Fault> {
        let kept = self.by_id(context, &uuid(*id.as_bytes())?).await?;
        if kept.state != "sent" {
            return Ok(true);
        }
        let call = ActionCall {
            action: kept.spec.0,
            class: kept.spec.3,
            subject: &kept.subject,
            party: kept.party,
            change: kept.change.as_deref(),
            content: None,
            key: &kept.key,
            reason: &kept.reason,
        };
        match self.peers.act(principal, call).await {
            Ok(()) => {
                let entry = self
                    .entry(principal, APPROVE, None)
                    .party(kept.party)
                    .subject(&kept.subject)
                    .reason(&kept.reason);
                self.shift(context, &kept, "sent", "done", None, None, entry)
                    .await?;
                Ok(true)
            }
            // A refusal of a later try does not say what became of the first one.
            Err(ActFault::Refused(_)) => {
                self.peers.raise("ops.actionUnanswered", &kept.key);
                Ok(true)
            }
            Err(ActFault::Lost) => Ok(false),
        }
    }
}
