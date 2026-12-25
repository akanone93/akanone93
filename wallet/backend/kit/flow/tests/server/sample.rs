// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A loan whose payout is made by the engine: the record, the engine as a fake and the job of
//! the step. `amount` of the record counts how often it was completed.

use std::collections::BTreeMap;
use std::future::pending;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use kit_db::{At, Cause, Context, DbError, Digest, Reason};
use kit_flow::{Begun, Open, Settings, Step, begin, end, still_open};
use kit_ids::{Clock, FixedClock, Instant};
use kit_jobs::{Job, Plan, Ran, Runner, Running, Task, Trouble};
use tokio::sync::Notify;

use crate::harness::TestDb;
use crate::modules::Sample;

kit_db::shared_queries! {
    list = records;
    /// Adds a record that waits for its payout.
    write AddRecord = "tests/server/queries/add_record.sql": (&'a str) -> ();
    /// Completes the record.
    write Activate = "tests/server/queries/activate_record.sql": (&'a str) -> ();
}

pub(crate) const PAY_OUT: Step = Step::new("lending.PayOut", "engine", "movement.Submit");
pub(crate) const LOAN: &str = "lon_01jv000000e00800000000000m";
pub(crate) const CONTENT: Digest = Digest::new([3; 32]);
pub(crate) const START: i64 = 1_790_000_000_000;
/// State and number of attempts of the entries of the step, oldest first.
pub(crate) const STEPS: &str = "SELECT coalesce(string_agg(
    concat_ws(':', left(key, 4), state), ',' ORDER BY id), '') FROM sample.kit_jobs";
pub(crate) const COMPLETED: &str = "SELECT sum(amount) FROM sample.items";

/// The asked part: it keeps each key once with its content.
#[derive(Default)]
pub(crate) struct Engine {
    payouts: Mutex<BTreeMap<String, Digest>>,
    /// How often it was asked to do something.
    pub(crate) requests: AtomicU32,
    /// While set, no question is answered.
    pub(crate) silent: AtomicBool,
}

impl Engine {
    pub(crate) fn send(&self, key: &str, content: Digest) {
        self.requests.fetch_add(1, Ordering::Relaxed);
        let mut payouts = self.payouts.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(*payouts.entry(key.to_owned()).or_insert(content), content);
    }

    pub(crate) fn payouts(&self) -> usize {
        let payouts = self.payouts.lock().unwrap_or_else(PoisonError::into_inner);
        payouts.len()
    }

    fn knows(&self, key: &str) -> bool {
        let payouts = self.payouts.lock().unwrap_or_else(PoisonError::into_inner);
        payouts.contains_key(key)
    }
}

/// The job of the step.
pub(crate) struct PayOut {
    pub(crate) engine: Engine,
    pub(crate) clock: FixedClock,
    pub(crate) settings: Settings,
    plan: Plan,
    /// The next completion stops inside its transaction and never ends.
    pub(crate) stop_inside: AtomicBool,
    /// The next run waits after the answer of the engine.
    pub(crate) pause: AtomicBool,
    pub(crate) there: Notify,
    pub(crate) go: Notify,
}

impl PayOut {
    pub(crate) fn new() -> Arc<Self> {
        let settings = Settings::default();
        Arc::new(Self {
            engine: Engine::default(),
            clock: FixedClock::new(Instant::from_unix_millis(START).unwrap()),
            settings,
            plan: PAY_OUT.plan(settings),
            stop_inside: AtomicBool::new(false),
            pause: AtomicBool::new(false),
            there: Notify::new(),
            go: Notify::new(),
        })
    }

    /// Moves the clock to so many milliseconds after its start.
    pub(crate) fn set(&self, millis: i64) {
        let moment = START.saturating_add(millis);
        self.clock.set(Instant::from_unix_millis(moment).unwrap());
    }

    pub(crate) fn now(&self) -> At {
        At(self.clock.now())
    }

    /// Completes the record in a transaction of its own, if the step ends with it. The job and
    /// the receiver of an event both do exactly this.
    pub(crate) async fn complete(&self, ctx: &mut Context, key: &str) -> Result<bool, DbError> {
        ctx.transaction_boxed(Cause::job("lending.PayOut"), |tx| {
            Box::pin(async move {
                let first = end(tx, Sample, &PAY_OUT, key).await?;
                if first {
                    tx.run::<Activate<Sample>>((key,)).await?;
                }
                if self.stop_inside.swap(false, Ordering::Relaxed) {
                    self.there.notify_one();
                    pending::<()>().await;
                }
                Ok(first)
            })
        })
        .await
    }

    async fn unanswered(&self, ctx: &mut Context, open: &Open) -> Trouble {
        let after = self.settings.staff_after();
        still_open(ctx, Sample, &PAY_OUT, open, after, self.now()).await
    }
}

impl Job for PayOut {
    fn plan(&self) -> &Plan {
        &self.plan
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let Some(open) = Open::of(task) else {
                return Err(Trouble::Never(Reason::new("no_step")));
            };
            assert_eq!(
                (open.part(), open.operation()),
                ("engine", "movement.Submit")
            );
            if self.engine.silent.load(Ordering::Relaxed) {
                return Err(self.unanswered(ctx, &open).await);
            }
            if !self.engine.knows(open.key()) {
                assert!(open.carries(CONTENT));
                self.engine.send(open.key(), CONTENT);
                return Err(self.unanswered(ctx, &open).await);
            }
            if self.pause.swap(false, Ordering::Relaxed) {
                self.there.notify_one();
                self.go.notified().await;
            }
            let done = self.complete(ctx, open.key()).await;
            done.map(|_| ())
                .map_err(|_| Trouble::Again(Reason::new("database")))
        })
    }
}

/// The change of the module: the record and the stored step in one transaction.
pub(crate) async fn tap(
    ctx: &mut Context,
    job: &PayOut,
    key: &str,
    content: Digest,
) -> Result<Begun, DbError> {
    ctx.transaction_boxed(Cause::operation("lending.Accept"), |tx| {
        Box::pin(async move {
            let (now, settings) = (job.now(), job.settings);
            let begun = begin(tx, Sample, &PAY_OUT, settings, key, content, now).await?;
            if begun == Begun::New {
                tx.run::<AddRecord<Sample>>((key,)).await?;
            }
            Ok(begun)
        })
    })
    .await
}

pub(crate) async fn run_next(database: &TestDb<'_>, job: &PayOut) -> Option<Ran> {
    let database = database.open("part_one");
    let jobs: [&dyn Job; 1] = [job];
    let runner = Runner::new(Sample, &database, &job.clock, &jobs);
    runner.run_next().await.unwrap()
}
