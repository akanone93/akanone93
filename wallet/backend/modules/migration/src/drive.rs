// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work that no request does: one function that a program calls again and again. Two
//! instances may call it at the same time: every step takes its rows under a lock or repeats
//! one key, so nothing has a second effect.

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::MigrationRunId;
use kit_money::Money;

use crate::common::{locked, run_id};
use crate::exceptions::{Item, raise};
use crate::fault::{Fault, refusal};
use crate::module::MigrationModule;
use crate::queries::{Accepted, Resumable, Rolling, WithdrawItem};
use crate::{MigrationError, Refusal};

/// What a pass found that is not done.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Driven {
    /// Accepted runs with what account 1200 still holds of them (MIG-044).
    pub rests: Vec<(MigrationRunId, Vec<Money>)>,
    /// Full exports that are not delivered and past their deadline (MIG-081).
    pub overdue: Vec<String>,
}

/// Another instance may have moved a run on since it was listed.
fn overtaken(refusal: &Refusal<MigrationError>) -> bool {
    matches!(refusal, Refusal::Module(MigrationError::RunState))
}

/// The first failure of a pass; a later step still runs.
#[derive(Default)]
struct Failures(Option<Refusal<MigrationError>>);

impl Failures {
    fn note<T: Default>(&mut self, done: Result<T, Refusal<MigrationError>>) -> T {
        match done {
            Ok(done) => done,
            Err(refusal) => {
                if !overtaken(&refusal) && self.0.is_none() {
                    self.0 = Some(refusal);
                }
                T::default()
            }
        }
    }
}

impl MigrationModule {
    /// One pass over everything that waits: runs are taken up again, accepted runs are
    /// finished when account 1200 is cleared, old file content is removed and the queue of
    /// staff is told.
    ///
    /// # Errors
    ///
    /// The first failure, after every other step has had its turn.
    pub async fn drive(&self, ctx: &mut Context) -> Result<Driven, Refusal<MigrationError>> {
        let mut failures = Failures::default();
        let mut driven = Driven::default();
        let batches = usize::try_from(self.settings.batches_per_pass().max(1)).unwrap_or(1);
        for id in failures.note(listed(ctx, List::Waiting).await.map_err(refusal)) {
            let done = self.execute_batches(ctx, id, batches).await.map(drop);
            failures.note(done);
        }
        for id in failures.note(listed(ctx, List::Rolling).await.map_err(refusal)) {
            failures.note(self.undo(ctx, id).await.map_err(refusal));
        }
        for id in failures.note(listed(ctx, List::Accepted).await.map_err(refusal)) {
            let rest = failures.note(self.settle(ctx, id).await.map_err(refusal));
            if !rest.is_empty() {
                driven.rests.push((id, rest));
            }
        }
        failures.note(self.roll(ctx).await.map_err(refusal));
        failures.note(self.switches(ctx).await.map_err(refusal));
        driven.overdue = failures.note(self.leavings(ctx).await.map_err(refusal));
        failures.note(self.purge(ctx).await);
        failures.note(self.deliver_items(ctx).await.map_err(refusal));
        failures.0.map_or(Ok(driven), Err)
    }

    /// Finishes an accepted run, or raises its rest until account 1200 is cleared.
    async fn settle(&self, ctx: &mut Context, run: MigrationRunId) -> Result<Vec<Money>, Fault> {
        let rest = match self.finishing(ctx, run).await {
            Ok(rest) => rest,
            Err(Fault::Own(MigrationError::RunState)) => return Ok(Vec::new()),
            Err(other) => return Err(other),
        };
        let id = RowId::new(run.to_bytes());
        let open = !rest.is_empty();
        let boundary = Boundary::new("migration.Settle", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.Finish"), |tx| {
            Box::pin(async move {
                let held = locked(tx, id).await?;
                let item = Item::rest(id)?;
                if open && held.state == "accepted" && held.live() {
                    raise(tx, id, held.generation, vec![item]).await?;
                } else {
                    tx.run::<WithdrawItem>((&*item.id,)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(rest)
    }
}

#[derive(Clone, Copy)]
enum List {
    Waiting,
    Rolling,
    Accepted,
}

async fn listed(ctx: &mut Context, list: List) -> Result<Vec<MigrationRunId>, Fault> {
    let rows = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(match list {
                    List::Waiting => rx.all::<Resumable>(()).await?,
                    List::Rolling => rx.all::<Rolling>(()).await?,
                    List::Accepted => rx.all::<Accepted>(()).await?,
                })
            })
        })
        .await?;
    rows.into_iter().map(|row| run_id(row.0)).collect()
}
