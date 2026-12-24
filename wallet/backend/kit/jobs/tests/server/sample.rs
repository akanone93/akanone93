// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A kind of job of the sample module whose attempts follow a script, and ways to run it.

use std::collections::VecDeque;
use std::future::pending;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use kit_db::{At, Cause, Context, DbError, Reason};
use kit_ids::{Clock, FixedClock, Instant};
use kit_jobs::{Job, Plan, Ran, Runner, Running, Task, Trouble, add};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::harness::TestDb;
use crate::modules::Sample;

kit_db::shared_queries! {
    list = effects;
    /// Adds a row for each time that a job has an effect.
    write AddEffect = "tests/server/queries/add_effect.sql": (i64) -> ();
}

pub(crate) const START: i64 = 1_790_000_000_000;
pub(crate) const PLAN: Plan = Plan::new("sample.Work").with_attempts(4);
/// The keys of the jobs that had an effect, in the order of the keys.
pub(crate) const EFFECTS: &str =
    "SELECT coalesce(string_agg(amount::text, ',' ORDER BY amount), '')
    FROM sample.items";
/// State, attempts and fence of the jobs.
pub(crate) const JOBS: &str = "SELECT coalesce(string_agg(
    concat_ws(':', key, state, attempts, fence), ',' ORDER BY id), '') FROM sample.kit_jobs";
const REFUSED: Reason = Reason::new("refused");

/// What an attempt does. Without a word in the script it does its work.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Act {
    Refuse,
    Never,
    /// Waits for the test, then does the work.
    Pause,
    /// Says that it is there and never goes on: before its work, inside the transaction of its
    /// work, or after it.
    StopBefore,
    StopInside,
    StopAfter,
    /// Never ends and says nothing to the test.
    Hang,
}

/// The job with its script and what was seen of it.
pub(crate) struct Work {
    pub(crate) plan: Plan,
    script: Mutex<VecDeque<Act>>,
    /// The attempt and fence of every run.
    pub(crate) runs: Mutex<Vec<(String, u32, i64)>>,
    pub(crate) there: Notify,
    pub(crate) go: Notify,
}

impl Work {
    pub(crate) fn new(plan: Plan, script: &[Act]) -> Arc<Self> {
        Arc::new(Self {
            plan,
            script: Mutex::new(script.iter().copied().collect()),
            runs: Mutex::default(),
            there: Notify::new(),
            go: Notify::new(),
        })
    }

    pub(crate) fn seen(&self) -> Vec<(String, u32, i64)> {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn stop(&self) {
        self.there.notify_one();
        pending::<()>().await;
    }

    /// The effect and the end of the job in one transaction.
    async fn effect(&self, ctx: &mut Context, task: &Task, inside: bool) -> Result<(), DbError> {
        let number: i64 = task.key().parse().unwrap();
        ctx.transaction_boxed(Cause::job(self.plan.name()), |tx| {
            Box::pin(async move {
                tx.run::<AddEffect<Sample>>((number,)).await?;
                task.finish(tx, Sample).await?;
                if inside {
                    self.stop().await;
                }
                Ok(())
            })
        })
        .await
    }
}

impl Job for Work {
    fn plan(&self) -> &Plan {
        &self.plan
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let seen = (task.key().to_owned(), task.attempt(), task.fence());
            self.runs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(seen);
            let act = self
                .script
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            match act {
                Some(Act::Refuse) => return Err(Trouble::Again(REFUSED)),
                Some(Act::Never) => return Err(Trouble::Never(REFUSED)),
                Some(Act::Hang) => pending::<()>().await,
                Some(Act::StopBefore) => self.stop().await,
                Some(Act::Pause) => {
                    self.there.notify_one();
                    self.go.notified().await;
                }
                _ => {}
            }
            let inside = matches!(act, Some(Act::StopInside));
            let done = self.effect(ctx, task, inside).await;
            done.map_err(|_| Trouble::Again(Reason::new("database")))?;
            if matches!(act, Some(Act::StopAfter)) {
                self.stop().await;
            }
            Ok(())
        })
    }
}

pub(crate) fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(Instant::from_unix_millis(START).unwrap()))
}

/// Moves the clock to so many milliseconds after its start.
pub(crate) fn set(clock: &FixedClock, millis: i64) {
    let moment = START.saturating_add(millis);
    clock.set(Instant::from_unix_millis(moment).unwrap());
}

/// Adds the jobs with these keys, due now, and says which of them were new.
pub(crate) async fn add_jobs(
    ctx: &mut Context,
    clock: &FixedClock,
    plan: &Plan,
    keys: &[i64],
) -> Vec<bool> {
    let due = At(clock.now());
    let added: Result<_, DbError> = ctx
        .transaction_boxed(Cause::operation("sample.Ask"), |tx| {
            Box::pin(async move {
                let mut added = Vec::new();
                for key in keys {
                    added.push(add(tx, Sample, plan, key, b"", due).await?);
                }
                Ok(added)
            })
        })
        .await;
    added.unwrap()
}

/// One step of a runner with connections of its own, as a second instance has them.
pub(crate) async fn run_next(
    database: &TestDb<'_>,
    clock: &FixedClock,
    work: &Work,
) -> Option<Ran> {
    let database = database.open("part_one");
    let jobs: [&dyn Job; 1] = [work];
    let runner = Runner::new(Sample, &database, clock, &jobs);
    runner.run_next().await.unwrap()
}

/// The same as a task of its own, which a test can end as if its program had been killed.
#[expect(
    clippy::disallowed_methods,
    reason = "a test ends this task in the middle, which the kit of tasks never does"
)]
pub(crate) fn start(
    database: &TestDb<'_>,
    clock: &Arc<FixedClock>,
    work: &Arc<Work>,
) -> JoinHandle<Result<Option<Ran>, DbError>> {
    let database = database.open("part_one");
    let (clock, work) = (Arc::clone(clock), Arc::clone(work));
    tokio::spawn(async move {
        let jobs: [&dyn Job; 1] = [work.as_ref()];
        let runner = Runner::new(Sample, &database, clock.as_ref(), &jobs);
        runner.run_next().await
    })
}

/// Waits until the server has no open transaction of this database left, so that nothing of a
/// killed worker still holds a row.
pub(crate) async fn settled(database: &TestDb<'_>) {
    let open = format!(
        "SELECT count(*) FROM pg_stat_activity WHERE datname = '{}' AND xact_start IS NOT NULL \
            AND pid <> pg_backend_pid()",
        database.name
    );
    for _ in 0..200 {
        if database.ask(&open) == "0" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("a transaction stays open");
}
