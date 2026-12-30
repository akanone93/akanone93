// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of an approved run (§4): batches in the order of the objects, each committed
//! with its checkpoint. A stopped or doubled job repeats the same keys, so it has no second
//! effect (MIG-013, MIG-041).

use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MigrationRunId;
use kit_money::Money;
use serde_json::{Value, json};
use std::collections::BTreeSet;

use crate::apply::{Batch, Done, Todo};
use crate::common::{Run, locked, row_of, tell, view};
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::MigrationModule;
use crate::queries::{
    AddFigures, AddHistory, AddImported, AddOldCodes, AddRejections, Attempt, Balanced,
    BatchFailures, Checkpoint, MarkTaken, OldCodes, Pending, PostedSums, RecordLines, Resumable,
    SetSafeguarded, SetState, Startable, SumsMatch, TargetsTaken, UpdateImported, ZeroFigures,
};
use crate::{MigrationError, MigrationEvent, MigrationRunFailed, Refusal};

/// Where the work of a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// All batches are done and the totals agree.
    Compared,
    /// A batch failed after its attempts, or a control sum differs.
    Failed,
    /// Staff have paused the run.
    Paused,
    /// Another module did not answer, or there is no room; the job tries again.
    Waiting,
    /// The run is being rolled back; no new line is handed out.
    RollingBack,
}

fn cause() -> Cause {
    Cause::operation("migration.Execute")
}

impl MigrationModule {
    /// Does the work of an approved, running or failed run, up to its comparison.
    ///
    /// # Errors
    ///
    /// `WLT-2600` for another state, `WLT-2602` while another run is running, `WLT-2601`
    /// without both trials, or an error of the database.
    pub async fn execute(
        &self,
        ctx: &mut Context,
        run: MigrationRunId,
    ) -> Result<Progress, Refusal<MigrationError>> {
        self.work(ctx, run, usize::MAX).await.map_err(refusal)
    }

    /// The same, but at most so many batches: what remains is done later.
    ///
    /// # Errors
    ///
    /// As [`Self::execute`].
    pub async fn execute_batches(
        &self,
        ctx: &mut Context,
        run: MigrationRunId,
        batches: usize,
    ) -> Result<Progress, Refusal<MigrationError>> {
        self.work(ctx, run, batches).await.map_err(refusal)
    }

    /// Takes up every approved or running run again, after a start of the program.
    ///
    /// # Errors
    ///
    /// As [`Self::execute`].
    pub async fn resume(&self, ctx: &mut Context) -> Result<(), Refusal<MigrationError>> {
        let runs = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Resumable>(()).await?) })
            })
            .await
            .map_err(refusal)?;
        for (run,) in runs {
            let run = crate::common::run_id(run).map_err(refusal)?;
            self.execute(ctx, run).await?;
        }
        Ok(())
    }

    async fn work(
        &self,
        ctx: &mut Context,
        run_id: MigrationRunId,
        batches: usize,
    ) -> Result<Progress, Fault> {
        let id = row_of(run_id);
        self.begin(ctx, id).await?;
        for done in 0.. {
            let (run, todos) = self.next(ctx, id).await?;
            if run.paused {
                return Ok(Progress::Paused);
            }
            if todos.is_empty() {
                if run.rolling_back {
                    return Ok(Progress::RollingBack);
                }
                break;
            }
            if done >= batches || !self.settings.room() {
                return Ok(Progress::Waiting);
            }
            let batch = self.apply(ctx, id, &run, todos).await?;
            self.record(ctx, id, &batch).await?;
            if batch.unanswered {
                return self.missed(ctx, id).await;
            }
        }
        self.compare(ctx, run_id).await
    }

    /// Sets the run running; the database lets only one be (MIG-005).
    async fn begin(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let boundary = Boundary::new("migration.Begin", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["approved", "running", "failed"])?;
                if run.state == "running" {
                    return Ok(());
                }
                let (other, proven, unchanged) =
                    tx.optional::<Startable>((id,)).await?.ok_or(DAMAGED)?;
                if other {
                    return Err(Fault::Own(MigrationError::RunAlreadyActive));
                }
                if run.live() && !proven {
                    return Err(Fault::Own(MigrationError::TrialMissing));
                }
                if !unchanged {
                    return Err(Fault::General(GeneralError::StoppedForSafety));
                }
                // Two starts at once: the index of the running run refuses the second.
                tx.run::<SetState>((id, "running", None))
                    .await
                    .map_err(|_| Fault::Own(MigrationError::RunAlreadyActive))?;
                Ok(())
            })
        })
        .await
    }

    /// The next lines of one object type.
    async fn next(&self, ctx: &mut Context, id: RowId) -> Result<(Run, Vec<Todo>), Fault> {
        let size = i64::from(self.settings.batch().max(1));
        let boundary = Boundary::new("migration.Next", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["running"])?;
                // A paused run hands nothing out; a rolled back one only what it had handed out.
                let handed = tx
                    .all::<Pending>((id, run.generation, size, run.rolling_back))
                    .await?;
                let step = handed.first().map(|row| row.0);
                let rows: Vec<_> = handed.into_iter().filter(|r| Some(r.0) == step).collect();
                if let (false, Some(step), Some(last)) = (run.paused, step, rows.last()) {
                    tx.run::<MarkTaken>((id, run.generation, step, last.2))
                        .await?;
                }
                let todos = rows
                    .into_iter()
                    .map(|row| self.todo(id, run.generation, row))
                    .collect::<Result<_, _>>()?;
                Ok((run, todos))
            })
        })
        .await
    }

    /// Commits what a batch did, with the checkpoint.
    async fn record(&self, ctx: &mut Context, id: RowId, batch: &Batch) -> Result<(), Fault> {
        let days = i32::try_from(self.settings.old_code_lifetime_days()).map_err(|_| DAMAGED)?;
        let boundary = Boundary::new("migration.Record", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["running"])?;
                let environment = &*run.environment;
                let clashes = old_codes(tx, id, environment, &batch.codes, days).await?;
                let (mut lines, mut wrong) = (Vec::new(), Vec::new());
                let (mut added, mut changed) = (Vec::new(), Vec::new());
                let mut taken = taken_parties(tx, environment, &batch.done).await?;
                for done in &batch.done {
                    // MIG-022: one party has one old record, whatever an owner answers.
                    let other =
                        done.new_person() && !done.target.clone().is_some_and(|t| taken.insert(t));
                    let error = if clashes.contains(&done.line) {
                        Some("source_changed")
                    } else if other {
                        Some("party_taken")
                    } else {
                        done.error
                    };
                    if let Some((field, reason)) = done.note {
                        wrong.push(json!({"step": done.step, "object_type": done.object_type,
                            "line": done.line, "field": field, "reason": reason}));
                    }
                    let result = if error.is_some() {
                        "rejected"
                    } else {
                        done.result
                    };
                    lines.push(
                        json!({"step": done.step, "line": done.line, "result": result,
                        "error_code": error, "target": done.target}),
                    );
                    if let Some(reason) = error {
                        wrong.push(json!({"step": done.step, "object_type": done.object_type,
                            "line": done.line, "field": "line", "reason": reason}));
                        continue;
                    }
                    let row = json!({"object_type": done.object_type, "key_hash": done.key,
                        "target": done.target, "line": done.line, "content_hash": done.content});
                    if done.update {
                        changed.push(row);
                    } else if done.result != "skipped" {
                        added.push(row);
                    }
                }
                let text = |rows: Vec<Value>| Value::from(rows).to_string();
                let count = tx
                    .run::<RecordLines>((id, run.generation, &text(lines)))
                    .await?;
                tx.run::<AddRejections>((id, run.generation, &text(wrong)))
                    .await?;
                tx.run::<AddImported>((environment, id, &text(added)))
                    .await?;
                tx.run::<UpdateImported>((environment, id, &text(changed)))
                    .await?;
                let history = Value::from(batch.history.clone()).to_string();
                tx.run::<AddHistory>((environment, id, &history)).await?;
                let count = i64::try_from(count).map_err(|_| DAMAGED)?;
                tx.run::<Checkpoint>((id, count)).await?;
                Ok(())
            })
        })
        .await
    }

    /// Counts a batch that got no answer; after its attempts the run is failed.
    async fn missed(&self, ctx: &mut Context, id: RowId) -> Result<Progress, Fault> {
        let most =
            i32::try_from(self.settings.batch_attempts().clamp(1, 10)).map_err(|_| DAMAGED)?;
        let boundary = Boundary::new("migration.Missed", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["running"])?;
                if run.attempts.saturating_add(1) < most {
                    tx.run::<Attempt>((id,)).await?;
                    return Ok(Progress::Waiting);
                }
                // MIG-054: the failing lines are named; what was committed stays.
                tx.run::<BatchFailures>((id, run.generation)).await?;
                failed(tx, id, &run, "batch_failed").await?;
                Ok(Progress::Failed)
            })
        })
        .await
    }

    /// Old system, posted and safeguarded are one figure in every currency (MIG-042).
    async fn compare(&self, ctx: &mut Context, run_id: MigrationRunId) -> Result<Progress, Fault> {
        let id = row_of(run_id);
        let (run, _) = self.next(ctx, id).await?;
        let owners = self.environments.of(&run.environment);
        let owners = owners.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let Ok(safeguarded) = owners.safeguarded(run_id).await else {
            return self.missed(ctx, id).await;
        };
        let boundary = Boundary::new("migration.Compare", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            let safeguarded = &safeguarded;
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["running"])?;
                if run.paused || run.rolling_back {
                    return Ok(Progress::Paused);
                }
                let confirmed = amounts(safeguarded);
                tx.run::<SetSafeguarded>((id, &confirmed)).await?;
                let sums = tx.all::<PostedSums>((id,)).await?;
                let posted: Vec<Value> = sums
                    .iter()
                    .map(|(currency, posted, _)| json!({"currency": currency, "amount": posted}))
                    .collect();
                tx.run::<ZeroFigures>((id, "real")).await?;
                tx.run::<AddFigures>((id, "real", &Value::from(posted).to_string()))
                    .await?;
                // Money confirmed in a currency without a control total also differs.
                let stray = safeguarded.iter().any(|money| {
                    let code = money.currency().code();
                    money.minor_units() != 0 && !sums.iter().any(|s| s.0 == code)
                });
                let balanced = tx.optional::<Balanced>((id,)).await? == Some((true,))
                    && tx.optional::<SumsMatch>((id, true)).await? == Some((true,));
                if balanced && !stray {
                    tx.run::<SetState>((id, "compared", None)).await?;
                    Ok(Progress::Compared)
                } else {
                    failed(tx, id, &run, "balance_mismatch").await?;
                    Ok(Progress::Failed)
                }
            })
        })
        .await
    }
}

pub(crate) fn amounts(all: &[Money]) -> String {
    let rows: Vec<Value> = all
        .iter()
        .map(|m| json!({"currency": m.currency().code(), "amount": m.minor_units()}))
        .collect();
    Value::from(rows).to_string()
}

async fn failed(tx: &mut Tx<'_>, id: RowId, run: &Run, reason: &str) -> Result<(), Fault> {
    tx.run::<SetState>((id, "failed", Some(reason))).await?;
    let run_id = crate::common::run_id(id)?;
    // The view is read to prove that the failed run can still be shown.
    view(tx, id).await?;
    let code = if reason == "balance_mismatch" {
        "wlt_2607"
    } else {
        reason
    };
    let error_code = kit_contract::Code::parse(code).map_err(|_| DAMAGED)?;
    let event = MigrationRunFailed { run_id, error_code };
    tell(tx, run, run_id, MigrationEvent::RunFailed(event)).await
}

/// The parties of this batch that an old record already has.
async fn taken_parties(
    tx: &mut Tx<'_>,
    environment: &str,
    done: &[Done],
) -> Result<BTreeSet<String>, Fault> {
    let targets: Vec<&str> = done
        .iter()
        .filter(|d| d.new_person())
        .filter_map(|d| d.target.as_deref())
        .collect();
    let rows = tx
        .all::<TargetsTaken>((environment, &targets.join(",")))
        .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Puts the old codes into the table; gives the lines whose code means something else.
async fn old_codes(
    tx: &mut Tx<'_>,
    id: RowId,
    environment: &str,
    codes: &[(i32, String, String, String)],
    days: i32,
) -> Result<Vec<i32>, Fault> {
    if codes.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<Value> = codes
        .iter()
        .map(|(_, hash, till, merchant)| {
            json!({"value_hash": hash, "till": till, "merchant": merchant})
        })
        .collect();
    let rows = Value::from(rows).to_string();
    tx.run::<AddOldCodes>((environment, id, &rows, days))
        .await?;
    let kept = tx.all::<OldCodes>((environment, &rows)).await?;
    Ok(codes
        .iter()
        .filter(|(_, hash, till, merchant)| {
            !kept
                .iter()
                .any(|k| k.0 == *hash && k.1 == *merchant && k.2 == *till)
        })
        .map(|code| code.0)
        .collect())
}
