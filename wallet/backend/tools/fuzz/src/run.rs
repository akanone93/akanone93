// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Plays inputs against one reader and watches time, memory and ends of the program.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::{Changer, Target};

/// Most different outcomes that are kept as new beginnings.
const KEPT: usize = 4096;
/// Inputs between two looks at the memory.
const LOOK: u64 = 256;

/// When a run ends and what an input may cost.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The run ends after this time.
    pub time: Duration,
    /// The run ends after this many inputs.
    pub inputs: u64,
    /// One input may take no longer.
    pub one: Duration,
    /// The program may grow by no more bytes.
    pub memory: u64,
}

/// What a run has found.
#[derive(Debug)]
pub struct Report {
    /// Inputs that were read.
    pub inputs: u64,
    /// Different outcomes.
    pub outcomes: usize,
    /// The first input that failed, and why.
    pub failed: Option<(Vec<u8>, String)>,
}

/// The largest size that this program has had, where the system tells it.
fn largest_size() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let kilobytes = line.and_then(|line| line.split_whitespace().next()?.parse().ok());
    kilobytes.unwrap_or(0_u64).saturating_mul(1024)
}

/// Reads one input: its outcome, or why it failed.
fn once(target: Target, input: &[u8]) -> Result<String, String> {
    catch_unwind(AssertUnwindSafe(|| (target.read)(input)))
        .unwrap_or_else(|_| Err("the reader ended the program".to_owned()))
}

/// Plays one stored input, within its time.
///
/// # Errors
/// Why it failed.
pub fn play(target: Target, input: Vec<u8>, one: Duration) -> Result<(), String> {
    let (done, end) = sync_channel(1);
    thread::spawn(move || done.send(once(target, &input)));
    match end.recv_timeout(one) {
        Ok(outcome) => outcome.map(|_| ()),
        Err(_) => Err("the reader did not end".to_owned()),
    }
}

type Shared = Arc<Mutex<Vec<u8>>>;

#[expect(
    clippy::disallowed_methods,
    reason = "a run of the tool is measured with the clock of the machine"
)]
fn work(target: Target, seed: u64, limits: Limits, now: &Shared, beat: &SyncSender<Report>) {
    let mut changer = Changer::new(seed, (target.good)());
    let mut outcomes = BTreeSet::new();
    let (start, size) = (Instant::now(), largest_size());
    let mut inputs = 0_u64;
    let mut failed = None;
    let goes_on = |inputs: u64| inputs < limits.inputs && start.elapsed() < limits.time;
    while failed.is_none() && goes_on(inputs) {
        let input = changer.next_input();
        now.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(&input);
        inputs = inputs.saturating_add(1);
        match once(target, &input) {
            Ok(outcome) => {
                if outcomes.len() < KEPT && outcomes.insert(outcome) {
                    changer.keep(&input);
                }
            }
            Err(why) => failed = Some((input.clone(), why)),
        }
        if inputs.is_multiple_of(LOOK) {
            let grown = largest_size().saturating_sub(size);
            if failed.is_none() && grown > limits.memory {
                failed = Some((input, format!("the program grew by {grown} bytes")));
            }
            let _ = beat.send(Report {
                inputs,
                outcomes: outcomes.len(),
                failed: None,
            });
        }
    }
    let outcomes = outcomes.len();
    let _ = beat.send(Report {
        inputs,
        outcomes,
        failed,
    });
}

/// The last report of a run; an input that does not end is a failure.
fn watch(end: &Receiver<Report>, limits: Limits, now: &Shared) -> Report {
    let mut last = Report {
        inputs: 0,
        outcomes: 0,
        failed: None,
    };
    let patience = limits.one.saturating_mul(4);
    loop {
        match end.recv_timeout(patience) {
            Ok(report) => last = report,
            Err(RecvTimeoutError::Disconnected) => return last,
            Err(RecvTimeoutError::Timeout) => {
                let input = now.lock().unwrap_or_else(PoisonError::into_inner).clone();
                last.failed = Some((input, "the reader did not end".to_owned()));
                return last;
            }
        }
    }
}

/// Plays changed inputs against one reader until a limit or the first failure.
#[must_use]
pub fn run(target: Target, seed: u64, limits: Limits) -> Report {
    let now = Shared::default();
    let (beat, end) = sync_channel(1);
    let shared = Arc::clone(&now);
    thread::spawn(move || work(target, seed, limits, &shared, &beat));
    watch(&end, limits, &now)
}
