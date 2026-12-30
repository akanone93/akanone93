// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tasks that are kept, and ended before the program ends.

use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};

/// The tasks of a program. Every task belongs to a group; when the group is dropped, its tasks
/// are cancelled.
#[derive(Debug)]
pub struct Tasks {
    running: JoinSet<()>,
    stop: watch::Sender<bool>,
}

/// Says when no new work may begin.
#[derive(Debug, Clone)]
pub struct Stopping(watch::Receiver<bool>);

/// How a group of tasks ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Every task has finished its work.
    Finished,
    /// So many tasks were cancelled when the time was over, or had ended by a fault.
    Cut(usize),
}

impl Default for Tasks {
    fn default() -> Self {
        Self::new()
    }
}

impl Tasks {
    /// A group without tasks.
    #[must_use]
    pub fn new() -> Self {
        Self {
            running: JoinSet::new(),
            stop: watch::Sender::new(false),
        }
    }

    /// The sign that this group is to end.
    #[must_use]
    pub fn stopping(&self) -> Stopping {
        Stopping(self.stop.subscribe())
    }

    /// Starts a task. It has to end soon after [`Stopping`] says so.
    pub fn start(&mut self, work: impl Future<Output = ()> + Send + 'static) {
        self.running.spawn(work);
    }

    /// Tells every task to stop and waits for their end, but no longer than the time of grace;
    /// then the rest is cancelled. A cancelled task loses nothing, because what it holds in the
    /// database is taken over after its time.
    pub async fn end(mut self, grace: Duration) -> Ended {
        self.stop.send_replace(true);
        #[expect(
            clippy::disallowed_methods,
            reason = "waiting is measured by the timer of the run time, which a test can hold still"
        )]
        let now = Instant::now();
        let deadline = now.checked_add(grace).unwrap_or(now);
        let mut cut: usize = 0;
        while let Ok(Some(ended)) = timeout_at(deadline, self.running.join_next()).await {
            if ended.is_err() {
                cut = cut.saturating_add(1);
            }
        }
        cut = cut.saturating_add(self.running.len());
        self.running.shutdown().await;
        if cut == 0 {
            Ended::Finished
        } else {
            Ended::Cut(cut)
        }
    }
}

impl Stopping {
    /// Whether no new work may begin.
    #[must_use]
    pub fn is_now(&self) -> bool {
        // Without its group there is nobody left who would wait for the task.
        *self.0.borrow() || self.0.has_changed().is_err()
    }

    /// Waits until no new work may begin.
    pub async fn wait(&mut self) {
        while !self.is_now() {
            if self.0.changed().await.is_err() {
                return;
            }
        }
    }
}

/// Whether a step has found something to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// There may be more; the next step follows at once.
    Busy,
    /// There was nothing, or it could not be done; the next step follows after a pause.
    Idle,
}

/// Repeats a step until the group is to end, with a pause after each one that found nothing. A
/// step that has begun is never cut off here.
pub async fn repeat_until<F, W>(mut stopping: Stopping, pause: Duration, mut step: F)
where
    F: FnMut() -> W,
    W: Future<Output = Step>,
{
    while !stopping.is_now() {
        if step().await == Step::Idle {
            // Whichever comes first: the end of the pause or the sign to stop.
            let _ = tokio::time::timeout(pause, stopping.wait()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::time::sleep;

    use super::*;

    // Verifies: ARC-022.
    #[tokio::test(start_paused = true)]
    async fn a_step_that_has_begun_is_finished_before_the_end() {
        let (steps, mut tasks) = (Arc::new(AtomicU32::new(0)), Tasks::new());
        let (seen, stopping) = (Arc::clone(&steps), tasks.stopping());
        tasks.start(repeat_until(stopping, Duration::from_secs(60), move || {
            let seen = Arc::clone(&seen);
            async move {
                sleep(Duration::from_secs(5)).await;
                seen.fetch_add(1, Ordering::Relaxed);
                Step::Idle
            }
        }));
        sleep(Duration::from_secs(66)).await;
        assert_eq!(tasks.end(Duration::from_secs(30)).await, Ended::Finished);
        assert_eq!(steps.load(Ordering::Relaxed), 2);
    }

    // Verifies: ARC-022.
    #[tokio::test(start_paused = true)]
    async fn a_task_that_does_not_end_is_cut_off_after_its_grace() {
        let mut tasks = Tasks::new();
        tasks.start(std::future::pending());
        tasks.start(async {});
        assert_eq!(tasks.end(Duration::from_secs(30)).await, Ended::Cut(1));
        assert_eq!(Tasks::default().end(Duration::ZERO).await, Ended::Finished);
    }

    // Verifies: ARC-022.
    #[tokio::test(start_paused = true)]
    async fn nothing_begins_after_the_group_is_gone() {
        let tasks = Tasks::new();
        let mut stopping = tasks.stopping();
        assert!(!stopping.is_now());
        drop(tasks);
        stopping.wait().await;
        assert!(stopping.is_now());
        repeat_until(stopping, Duration::from_secs(1), async || Step::Busy).await;
    }
}
