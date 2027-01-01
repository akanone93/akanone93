// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The jobs of a program (`ARC-107`, `ARC-108`). One register names each with its rhythm, the
//! longest time between two successes and what customers notice when it is missing. A program
//! serves only when it has started every job that the register gives to its module, and staff
//! hears of a job that is late.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_db::{Context, Database};
use kit_ids::Random;
use kit_jobs::Step;
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::alerts::Alerts;
use crate::ask::OnWork;
use crate::orders::Orders;
use crate::part::context_for;
use crate::run::StartFault;

/// The register of the jobs, `registers/parts/jobs.tsv`.
const REGISTER: &str = include_str!("../../../../registers/parts/jobs.tsv");

/// The longest that one step of a job may take in the database.
const STEP: Duration = Duration::from_mins(5);

/// What a step of a job says: [`Step::Busy`] if there may be more, nothing if it failed.
pub type Done = Option<Step>;
type Running = Pin<Box<dyn Future<Output = Done> + Send>>;
/// Begins a step that may take this long; nothing if there is no context for it.
type Work = Box<dyn Fn(Duration) -> Option<Running> + Send + Sync>;

/// A job as the register names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The module.
    pub module: &'static str,
    /// The program that runs it.
    pub program: &'static str,
    /// The name.
    pub job: &'static str,
    /// The operation of the module for which it asks others (`ARC-088`).
    pub purpose: &'static str,
    /// The pause after a step that found nothing.
    pub every: Duration,
    /// The longest time between two successes.
    pub longest: Duration,
    /// What customers notice when it is missing.
    pub effect: &'static str,
}

fn span(text: &str) -> Option<Duration> {
    let (count, unit) = text.split_once(' ')?;
    let one = match unit {
        "s" => 1,
        "min" => 60,
        "h" => 3_600,
        _ => return None,
    };
    let count: u64 = count.parse().ok().filter(|count| *count > 0)?;
    count.checked_mul(one).map(Duration::from_secs)
}

fn listed(line: &'static str) -> Option<Listed> {
    let mut cells = line.split('\t');
    let mut next = || cells.next().filter(|cell| !cell.is_empty());
    let found = Listed {
        module: next()?,
        program: next()?,
        job: next()?,
        purpose: next()?,
        every: span(next()?)?,
        longest: span(next()?)?,
        effect: next()?,
    };
    (cells.next().is_none() && found.every < found.longest).then_some(found)
}

/// Every job of the register; nothing if one of its lines is wrong.
#[must_use]
pub fn register() -> Option<Vec<Listed>> {
    let lines = REGISTER.lines().filter(|line| !line.starts_with('#'));
    lines.map(listed).collect()
}

/// What a job says that did its work, or not.
pub fn done<T, E>(result: Result<T, E>) -> Done {
    result.ok().map(|_| Step::Idle)
}

/// Starts every job of a module by its name in the register, each over a copy of `$module`.
#[macro_export]
macro_rules! jobs {
    ($jobs:expr, $module:ident; $($job:ident => |$context:ident| $step:expr;)+) => {
        $jobs
            $(.with(stringify!($job), {
                let held = $module.clone();
                move |mut $context| {
                    let $module = held.clone();
                    async move { $step }
                }
            }))+
            .all()?
    };
}

/// Why a program does not start its jobs.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JobFault {
    /// A line of the register cannot be read.
    #[error("the register of jobs cannot be read")]
    Register,
    /// The register gives this job to the module, and the program does not have it.
    #[error("the job {0} of the register is not started")]
    Missing(&'static str),
    /// The program has a job, or a purpose, that the register or the module does not know.
    #[error("the job {0} is not registered")]
    Unknown(&'static str),
}

impl From<JobFault> for StartFault {
    fn from(fault: JobFault) -> Self {
        Self::Jobs(fault.to_string())
    }
}

/// Whether the jobs of a module rest now.
type Rests = Arc<dyn Fn() -> bool + Send + Sync>;

/// The jobs of one module.
pub struct Jobs {
    module: Module,
    alerts: Alerts,
    random: Arc<dyn Random>,
    database: Database,
    rests: Rests,
    added: Vec<(&'static str, Work)>,
}

impl Jobs {
    /// No job yet. All of them rest for as long as `orders` hold the module or are unknown.
    #[must_use]
    pub fn new(
        module: Module,
        database: Database,
        orders: Arc<Orders>,
        alerts: Alerts,
        random: Arc<dyn Random>,
    ) -> Self {
        Self {
            module,
            alerts,
            random,
            database,
            rests: Arc::new(move || orders.rests(module)),
            added: Vec::new(),
        }
    }

    /// Adds the job of this name.
    #[must_use]
    pub fn with<F>(
        mut self,
        job: &'static str,
        work: impl Fn(Context) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Done> + Send + 'static,
    {
        let (database, random) = (self.database.clone(), self.random.clone());
        let step = move |time| {
            let ctx = context_for(&database, random.as_ref(), "job", time)?;
            let running: Running = Box::pin(work(ctx));
            Some(running)
        };
        self.added.push((job, Box::new(step)));
        self
    }

    /// Compares the jobs with the register. What it gives back runs them and never ends.
    ///
    /// # Errors
    /// A job that is missing or not registered.
    pub fn all(self) -> Result<impl Future<Output = ()> + Send, JobFault> {
        let all = register().ok_or(JobFault::Register)?;
        let own = all
            .into_iter()
            .filter(|listed| listed.module == self.module.name());
        let pairs = paired(own.collect(), self.added)?;
        if let Some((listed, _)) = pairs
            .iter()
            .find(|(listed, _)| !self.module.purposes().contains(&listed.purpose))
        {
            return Err(JobFault::Unknown(listed.job));
        }
        let (alerts, rests) = (self.alerts, self.rests);
        Ok(async move {
            let mut tasks = JoinSet::new();
            for (listed, work) in pairs {
                let watched = Watched::new(listed, alerts.clone());
                tasks.spawn(keep(watched, rests.clone(), work));
            }
            // A job never ends by itself; without a job there is nothing to wait for.
            while tasks.join_next().await.is_some() {}
            std::future::pending::<()>().await;
        })
    }
}

/// Each job of the register with its work.
fn paired(
    mut own: Vec<Listed>,
    added: Vec<(&'static str, Work)>,
) -> Result<Vec<(Listed, Work)>, JobFault> {
    let mut pairs = Vec::new();
    for (job, work) in added {
        let at = own.iter().position(|listed| listed.job == job);
        pairs.push((own.swap_remove(at.ok_or(JobFault::Unknown(job))?), work));
    }
    match own.first() {
        Some(missing) => Err(JobFault::Missing(missing.job)),
        None => Ok(pairs),
    }
}

/// How often a job that has to rest looks whether it may work again. A program knows its
/// orders only some moments after its start, and a daily job must not miss its day for them.
const REST: Duration = Duration::from_secs(5);

/// Repeats a job for as long as the program runs. Each step is a task of its own, so that a
/// fault in it ends nothing else.
async fn keep(mut watched: Watched, rests: Rests, work: Work) {
    let listed = watched.listed;
    loop {
        let mut done = None;
        let mut pause = listed.every;
        if rests() {
            pause = pause.min(REST);
        } else {
            let mut running = JoinSet::new();
            if let Some(step) = work(STEP.min(listed.longest)) {
                running.spawn(OnWork::purpose(listed.purpose).during(step));
            }
            let ended = watched.until(running.join_next()).await;
            done = ended.and_then(Result::ok).flatten();
            watched.ended(done.is_some());
        }
        if done != Some(Step::Busy) {
            watched.until(tokio::time::sleep(pause)).await;
        }
    }
}

/// The moment from which a span is counted.
#[expect(
    clippy::disallowed_methods,
    reason = "how long something takes, never a time that is kept"
)]
fn passed() -> Instant {
    Instant::now()
}

/// When a job was last well, and what staff knows of it.
struct Watched {
    listed: Listed,
    alerts: Alerts,
    good: Instant,
    /// The last alert that it is late, or the last success.
    told: Instant,
    well: bool,
}

impl Watched {
    fn new(listed: Listed, alerts: Alerts) -> Self {
        let now = passed();
        Self {
            listed,
            alerts,
            good: now,
            told: now,
            well: true,
        }
    }

    /// Waits for something and says meanwhile that the job is late, once in each longest time.
    async fn until<T>(&mut self, wait: impl Future<Output = T>) -> T {
        let mut wait = std::pin::pin!(wait);
        loop {
            let left = self.listed.longest.saturating_sub(self.told.elapsed());
            tokio::select! {
                biased;
                found = &mut wait => return found,
                () = tokio::time::sleep(left) => {
                    self.told = passed();
                    let (job, effect) = (self.listed.job, self.listed.effect);
                    self.alerts.late(job, effect, self.good.elapsed());
                }
            }
        }
    }

    /// A failure is told once, until the job is well again.
    fn ended(&mut self, well: bool) {
        if well {
            self.good = passed();
            self.told = self.good;
        } else if self.well {
            self.alerts.failed(self.listed.job);
        }
        self.well = well;
    }
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
