// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Doing the jobs that are due.

use std::pin::Pin;

use kit_db::{
    At, Cause, Context, Database, DbError, Deadline, Digest, Owner, Principal, Reason, Request,
    Trace,
};
use kit_ids::Clock;

use crate::queries::{FindState, FinishJob, ForgetJobs, RefuseJob, TakeJob};
use crate::{Plan, Task};

const NO_ANSWER: Reason = Reason::new("no_answer");

/// Why an attempt did not succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// It is tried again, as long as attempts are left.
    Again(Reason),
    /// Another attempt cannot succeed; the job goes to the list of failed jobs at once.
    Never(Reason),
}

/// The work of a job as a future.
pub type Running<'a> = Pin<Box<dyn Future<Output = Result<(), Trouble>> + Send + 'a>>;

/// A kind of job of a module.
pub trait Job: Send + Sync {
    /// Its name and limits.
    fn plan(&self) -> &Plan;

    /// Does the job. It may run again, also after it was done, and at the same time elsewhere;
    /// the transaction that has the effect calls [`Task::finish`]. A job without an effect in
    /// the database just returns.
    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a>;
}

/// What became of a job that was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// It is done.
    Done,
    /// It waits for its next attempt.
    Again(Reason),
    /// It stands in the list of failed jobs, and an alarm has to be raised.
    Failed {
        /// The name of the job.
        name: &'static str,
        /// Why.
        reason: Reason,
    },
    /// Somebody else holds it, or it was settled, also by its own work; nothing was noted.
    Lost,
}

/// Runs the jobs of one module. Any number of runners may work at the same time, in one program
/// or in several.
pub struct Runner<'a, M> {
    module: M,
    database: &'a Database,
    clock: &'a dyn Clock,
    jobs: &'a [&'a dyn Job],
}

/// A job that was taken, with the request that asked for it.
struct Taken<'a> {
    job: &'a dyn Job,
    task: Task,
    trace: Trace,
    hash: Digest,
}

impl<'a, M: Owner> Runner<'a, M> {
    /// A runner for these kinds of job. Others are left to other runners.
    #[must_use]
    pub const fn new(
        module: M,
        database: &'a Database,
        clock: &'a dyn Clock,
        jobs: &'a [&'a dyn Job],
    ) -> Self {
        Self {
            module,
            database,
            clock,
            jobs,
        }
    }

    /// Takes one job that is due and does it. `None` means that nothing is due.
    ///
    /// # Errors
    /// Every `DbError` around the job. What was done but not noted is done again.
    pub async fn run_next(&self) -> Result<Option<Ran>, DbError> {
        let Some(taken) = self.take().await? else {
            return Ok(None);
        };
        let plan = *taken.job.plan();
        // The attempts before this one ended without a word, for example with their program.
        let result = if taken.task.attempt > plan.attempts() {
            Err(Trouble::Never(NO_ANSWER))
        } else {
            let mut ctx = self.context(&plan, taken.trace, taken.hash)?;
            let deadline = ctx.deadline();
            let work = taken.job.run(&mut ctx, &taken.task);
            deadline
                .limit(work)
                .await
                .unwrap_or(Err(Trouble::Again(NO_ANSWER)))
        };
        self.note(&plan, &taken, result).await.map(Some)
    }

    /// Removes jobs that have been done for more than 7 days. Returns how many; 1000 or more
    /// mean that there may be others.
    ///
    /// # Errors
    /// Every `DbError`.
    pub async fn forget_past(&self) -> Result<usize, DbError> {
        let plan = Plan::new("jobs.Forget");
        self.context(&plan, Trace::new([0; 16]), Digest::new([0; 32]))?
            .transaction_boxed(Cause::job(plan.name()), |tx| {
                Box::pin(async move { Ok(tx.take::<ForgetJobs<M>>(()).await?.len()) })
            })
            .await
    }

    /// A context of its own for each attempt, with the trace of the request that added the job.
    fn context(&self, plan: &Plan, trace: Trace, hash: Digest) -> Result<Context, DbError> {
        let principal = Principal::parse(M::MODULE.name())?;
        let request = Request {
            trace,
            hash,
            principal,
        };
        let deadline = Deadline::after(plan.time());
        Ok(Context::new(self.database, deadline, request))
    }

    async fn take(&self) -> Result<Option<Taken<'a>>, DbError> {
        let now = At(self.clock.now());
        let names: Vec<&str> = self.jobs.iter().map(|job| job.plan().name()).collect();
        let holds: Vec<At> = self
            .jobs
            .iter()
            .map(|job| now.later(job.plan().hold()))
            .collect();
        let values = (names.as_slice(), names.as_slice(), holds.as_slice(), now);
        let plan = Plan::new("jobs.Take");
        let rows = self
            .context(&plan, Trace::new([0; 16]), Digest::new([0; 32]))?
            .transaction_boxed(Cause::job(plan.name()), |tx| {
                Box::pin(tx.take::<TakeJob<M>>(values))
            })
            .await;
        let rows: Vec<_> = rows?;
        let Some((id, name, key, content, trace, attempts, fence, hash)) = rows.into_iter().next()
        else {
            return Ok(None);
        };
        let job = self.jobs.iter().find(|job| job.plan().name() == name);
        let task = Task {
            id,
            key,
            content,
            attempt: u32::try_from(attempts).unwrap_or(u32::MAX),
            fence,
        };
        Ok(job.map(|job| Taken {
            job: *job,
            task,
            trace,
            hash,
        }))
    }

    /// Notes the result, unless the job has noted it itself or belongs to somebody else.
    async fn note(
        &self,
        plan: &Plan,
        taken: &Taken<'_>,
        result: Result<(), Trouble>,
    ) -> Result<Ran, DbError> {
        let (id, fence) = (taken.task.id, taken.task.fence);
        let (ran, again) = match result {
            Ok(()) => (Ran::Done, None),
            Err(trouble) => {
                let (reason, rest) = match trouble {
                    Trouble::Again(reason) => (reason, plan.rest_after(taken.task.attempt)),
                    Trouble::Never(reason) => (reason, None),
                };
                let name = plan.name();
                let ran = rest.map_or(Ran::Failed { name, reason }, |_| Ran::Again(reason));
                let again = rest.map(|rest| At(self.clock.now()).later(rest));
                (ran, again)
            }
        };
        let mut ctx = self.context(plan, taken.trace, taken.hash)?;
        let noted: Option<(String, i64)> = ctx
            .transaction_boxed(Cause::job(plan.name()), |tx| {
                Box::pin(async move {
                    let noted = match ran {
                        Ran::Again(reason) | Ran::Failed { reason, .. } => {
                            let values = (id, fence, reason.as_str(), again);
                            tx.run::<RefuseJob<M>>(values).await?
                        }
                        Ran::Done | Ran::Lost => tx.run::<FinishJob<M>>((id, fence)).await?,
                    };
                    if noted == 1 {
                        return Ok(None);
                    }
                    tx.optional::<FindState<M>>((id,)).await
                })
            })
            .await
            .map_err(|error: DbError| error)?;
        Ok(match noted {
            None => ran,
            Some((state, holder)) if state == "done" && holder == fence => Ran::Done,
            Some(_) => Ran::Lost,
        })
    }

    /// The module whose jobs run.
    #[must_use]
    pub const fn module(&self) -> M {
        self.module
    }
}
