// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::disallowed_methods,
    reason = "a failed step stops the test; one job breaks on purpose; values of the test alone"
)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use kit_ids::{InstitutionId, SystemRandom};
use kit_telemetry::Sink;

use super::*;

const LISTED: Listed = Listed {
    module: "lending",
    program: "service",
    job: "day_end",
    purpose: "lending.RunDayEnd",
    every: Duration::from_secs(3_600),
    longest: Duration::from_hours(26),
    effect: "interest and arrears are not worked out",
};

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl Sink for Lines {
    fn offer(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
}

impl Lines {
    fn with(&self, word: &str) -> Vec<String> {
        let all = self.0.lock().unwrap();
        all.iter().filter(|l| l.contains(word)).cloned().collect()
    }
}

fn watched(lines: &Arc<Lines>) -> Watched {
    let institution = InstitutionId::parse("ins_01m8qedc00e008000000000001").unwrap();
    let random = Arc::new(SystemRandom);
    let alerts = Alerts::new(Module::Lending, institution, random, lines.clone());
    Watched::new(LISTED, alerts)
}

fn work(step: impl Fn() -> Done + Send + Sync + 'static) -> Work {
    let step = Arc::new(step);
    Box::new(move |_| {
        let step = step.clone();
        Some(Box::pin(async move { step() }))
    })
}

fn hours(count: u64) -> Duration {
    Duration::from_hours(count)
}

// Verifies: ARC-107.
#[test]
fn every_line_of_the_register_is_read_and_names_an_operation_of_its_module() {
    let all = register().unwrap();
    assert_ne!(all, []);
    let mut names = std::collections::BTreeSet::new();
    for listed in &all {
        let mut modules = Module::ALL.iter();
        let module = modules.find(|m| m.name() == listed.module).unwrap();
        assert!(module.purposes().contains(&listed.purpose), "{listed:?}");
        let part = kit_request::Part::home(*module).unwrap().name();
        assert_eq!(part.split('/').next(), Some(listed.program), "{listed:?}");
        assert!(names.insert((listed.module, listed.job)), "{listed:?}");
    }
    assert!(listed("a\tb\tc\td\t1 h\t1 h\te").is_none());
    assert!(listed("a\tb\tc\td\t0 s\t1 h\te").is_none());
    assert!(listed("a\tb\tc\td\t1 s\t1 h").is_none());
}

// Verifies: ARC-107.
#[test]
fn a_job_that_is_missing_or_not_registered_stops_the_start() {
    let idle = || work(|| Some(Step::Idle));
    let missing = paired(vec![LISTED], Vec::new());
    assert_eq!(missing.err(), Some(JobFault::Missing("day_end")));
    let unknown = paired(vec![LISTED], vec![("day_end", idle()), ("other", idle())]);
    assert_eq!(unknown.err(), Some(JobFault::Unknown("other")));
    assert_eq!(
        paired(vec![LISTED], vec![("day_end", idle())])
            .unwrap()
            .len(),
        1
    );
}

// Example: ARC-108/a.
#[tokio::test(start_paused = true)]
async fn a_job_without_success_is_told_to_staff_with_its_effect() {
    let lines = Arc::new(Lines::default());
    let job = keep(watched(&lines), Arc::new(|| false), work(|| None));
    let running = tokio::spawn(job);
    tokio::time::sleep(hours(25)).await;
    // The failure is told once, not at every step.
    assert_eq!(lines.with("job_failed").len(), 1);
    assert_eq!(lines.with("job_late"), Vec::<String>::new());
    tokio::time::sleep(hours(2)).await;
    let late = lines.with("job_late");
    assert_eq!(late.len(), 1);
    assert!(
        late.iter()
            .all(|l| l.contains("day_end") && l.contains(LISTED.effect))
    );
    tokio::time::sleep(hours(26)).await;
    assert_eq!(lines.with("job_late").len(), 2);
    running.abort();
}

// Verifies: ARC-108.
#[tokio::test(start_paused = true)]
async fn a_step_that_hangs_is_late_and_one_that_breaks_is_tried_again() {
    let lines = Arc::new(Lines::default());
    let hangs: Work = Box::new(|_| Some(Box::pin(std::future::pending())));
    let running = tokio::spawn(keep(watched(&lines), Arc::new(|| false), hangs));
    tokio::time::sleep(hours(27)).await;
    assert_eq!(lines.with("job_late").len(), 1);
    running.abort();

    let (lines, steps) = (Arc::new(Lines::default()), Arc::new(AtomicU32::new(0)));
    let seen = steps.clone();
    let breaks = work(move || {
        assert!(
            seen.fetch_add(1, Ordering::SeqCst) > 0,
            "the first step breaks"
        );
        Some(Step::Idle)
    });
    let running = tokio::spawn(keep(watched(&lines), Arc::new(|| false), breaks));
    tokio::time::sleep(hours(3)).await;
    assert_eq!(lines.with("job_failed").len(), 1);
    assert!(steps.load(Ordering::SeqCst) >= 3);
    running.abort();
}

// Verifies: ARC-108.
#[tokio::test(start_paused = true)]
async fn jobs_rest_while_a_stop_holds_and_a_busy_one_goes_on_at_once() {
    let (lines, stopped) = (Arc::new(Lines::default()), Arc::new(AtomicBool::new(true)));
    let steps = Arc::new(AtomicU32::new(0));
    let (seen, held) = (steps.clone(), stopped.clone());
    let busy = work(move || {
        let done = seen.fetch_add(1, Ordering::SeqCst);
        Some(if done < 4 { Step::Busy } else { Step::Idle })
    });
    let rests: Rests = Arc::new(move || held.load(Ordering::SeqCst));
    let running = tokio::spawn(keep(watched(&lines), rests, busy));
    tokio::time::sleep(hours(27)).await;
    // Nothing was done, and staff knows it.
    assert_eq!(steps.load(Ordering::SeqCst), 0);
    assert_eq!(lines.with("job_late").len(), 1);
    stopped.store(false, Ordering::SeqCst);
    // It does not wait out the pause of the job once it may work again.
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(steps.load(Ordering::SeqCst), 5);
    running.abort();
}
