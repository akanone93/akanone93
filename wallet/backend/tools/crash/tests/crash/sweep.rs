// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The runs of one flow: without a stop, with a stop at a boundary, with a second stop during
//! the recovery, and with a lost service in place of the stop (`VER-051` to `VER-053`).

use std::collections::{BTreeSet, VecDeque};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::judge::{Action, Judge, ORDERS, Run, Service, Stop};
use crate::proxy;

/// How long a start of the program may take until the flow has ended (`MOV-061`).
const WAIT: Duration = Duration::from_secs(30);
/// Runs side by side.
const WORKERS: usize = 4;

/// The world of one run, made by the flow that is tested.
pub(crate) trait Stage {
    /// The name of the flow, and what its child is told after the ports.
    fn orders(&self, start: usize, said: Option<&str>) -> (&'static str, String);
    /// Waits until the database has ended what a killed program had sent.
    fn settle(&self);
    /// What is wrong now, at any moment of a flow.
    fn wrong(&self, run: &Run) -> Vec<String>;
    /// Everything that the flow has left, without IDs and times.
    fn outcome(&self, run: &Run) -> String;
}

/// A flow that the crash test knows.
pub(crate) trait Subject: Sync {
    fn stage(&self, runtime: &tokio::runtime::Runtime) -> Box<dyn Stage>;
    /// Whether the connector of the doubles refuses what it receives.
    fn connector_refuses(&self) -> bool {
        false
    }
    /// The port of the database server.
    fn upstream(&self) -> u16;
    /// Whether the proxy takes each commit as boundaries.
    fn commits(&self) -> bool;
    /// What this flow calls and can therefore lose.
    fn services(&self) -> &'static [Service];
}

/// Every how many stops of a kind one is run; 0 for none of the kind.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spread {
    pub(crate) single: usize,
    pub(crate) lost: usize,
    pub(crate) second: usize,
    /// Ends at the first finding.
    pub(crate) first_only: bool,
}

impl Spread {
    /// Every boundary: the full run.
    pub(crate) const FULL: Self = Self {
        single: 1,
        lost: 1,
        second: 1,
        first_only: false,
    };
}

#[derive(Default)]
pub(crate) struct Report {
    pub(crate) findings: Vec<String>,
    /// The boundaries at which some run has stopped, and all that some run has reached.
    pub(crate) stopped: BTreeSet<String>,
    pub(crate) reached: BTreeSet<String>,
    pub(crate) runs: usize,
    /// The boundaries of the run without a stop.
    pub(crate) boundaries: usize,
}

/// What one run showed.
struct Seen {
    findings: Vec<String>,
    traces: Vec<Vec<String>>,
    outcome: String,
}

struct Worker<'a> {
    subject: &'a dyn Subject,
    judge: Arc<Judge>,
    database_port: u16,
    runtime: tokio::runtime::Runtime,
}

impl<'a> Worker<'a> {
    fn new(subject: &'a dyn Subject) -> Self {
        let judge = Judge::listen();
        let database_port = proxy::listen(judge.clone(), subject.upstream(), subject.commits());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        Self {
            subject,
            judge,
            database_port,
            runtime,
        }
    }

    /// Starts the program and waits until it has ended or was killed.
    fn start(&self, orders: &str, plan: Option<Stop>) -> Option<String> {
        let mut run = self.judge.run();
        run.start(plan);
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--ignored", "--nocapture", "--quiet"])
            .env(ORDERS, orders)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        run.child = Some(child);
        drop(run);
        let begun = Instant::now();
        loop {
            let ended = self.judge.run().child.as_mut().unwrap().try_wait().unwrap();
            if ended.is_some() {
                break;
            }
            if begun.elapsed() > WAIT {
                self.judge.run().child.as_mut().unwrap().kill().unwrap();
                return Some("did not end within 30 s".to_owned());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let child = self.judge.run().child.take().unwrap();
        let output = child.wait_with_output().unwrap();
        let killed =
            plan.is_some_and(|stop| stop.action == Action::Kill) && self.judge.run().struck;
        (!killed && !output.status.success()).then(|| {
            let said = String::from_utf8_lossy(&output.stderr).into_owned();
            format!("the program failed: {}", said.trim())
        })
    }

    /// A run on a fresh world: one start for each stop, then one that nothing stops.
    fn run(&self, stops: &[Stop]) -> Seen {
        let stage = self.subject.stage(&self.runtime);
        *self.judge.run() = Run::default();
        self.judge.run().memory.refusing = self.subject.connector_refuses();
        let (mut findings, mut traces) = (Vec::new(), Vec::new());
        for (start, plan) in stops.iter().map(Some).chain([None]).enumerate() {
            let said = self.judge.run().said.clone();
            let (flow, words) = stage.orders(start, said.as_deref());
            let ports = format!("{} {}", self.judge.control_port, self.database_port);
            let failed = self.start(&format!("{flow} {ports} {words}"), plan.copied());
            findings.extend(failed);
            let run = self.judge.run();
            traces.push(run.trace.clone());
            if plan.is_some() && !run.struck {
                findings.push(format!("no run of the boundary of start {start}"));
                break;
            }
            drop(run);
            stage.settle();
            findings.extend(stage.wrong(&self.judge.run()));
        }
        let outcome = stage.outcome(&self.judge.run());
        Seen {
            findings,
            traces,
            outcome,
        }
    }
}

/// Carries out the runs on several workers; `judge_one` sees each result.
fn all(
    subject: &dyn Subject,
    runs: Vec<Vec<Stop>>,
    first_only: bool,
    report: &Mutex<Report>,
    baseline: &str,
) -> Vec<(Vec<Stop>, Vec<Vec<String>>)> {
    let queue = Mutex::new(VecDeque::from(runs));
    let done = Mutex::new(Vec::new());
    let found = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                let worker = Worker::new(subject);
                while !(first_only && found.load(SeqCst)) {
                    let Some(stops) = queue.lock().unwrap().pop_front() else {
                        break;
                    };
                    let mut seen = worker.run(&stops);
                    if seen.outcome != baseline {
                        seen.findings.push(format!(
                            "an outcome that no run without a stop has:\n  {}\ninstead of\n  {baseline}",
                            seen.outcome
                        ));
                    }
                    let mut report = report.lock().unwrap();
                    report.runs += 1;
                    for (trace, stop) in seen.traces.iter().zip(&stops) {
                        if let Some(name) = trace.get(stop.at - 1) {
                            report.stopped.insert(name.clone());
                        }
                    }
                    report.reached.extend(seen.traces.iter().flatten().cloned());
                    if !seen.findings.is_empty() {
                        found.store(true, SeqCst);
                        let at = format!("{stops:?} [{}]", at_names(&stops, &seen.traces));
                        let said = seen.findings.join("; ");
                        report.findings.push(format!("{at}: {said}"));
                    }
                    done.lock().unwrap().push((stops, seen.traces));
                }
            });
        }
    });
    done.into_inner().unwrap()
}

fn at_names(stops: &[Stop], traces: &[Vec<String>]) -> String {
    let names: Vec<&str> = stops
        .iter()
        .zip(traces)
        .filter_map(|(stop, trace)| trace.get(stop.at - 1).map(String::as_str))
        .collect();
    names.join(", then ")
}

/// Questions of the test to the database of one run, past the proxy.
pub(crate) struct Ask {
    runtime: tokio::runtime::Runtime,
    client: tokio_postgres::Client,
}

impl Ask {
    pub(crate) fn new(port: u16, database: &str) -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut config = tokio_postgres::Config::new();
        config.host("127.0.0.1").port(port);
        config.user("postgres").dbname(database);
        let client = runtime.block_on(async {
            let (client, connection) = config.connect(tokio_postgres::NoTls).await.unwrap();
            tokio::spawn(connection);
            client
        });
        Self { runtime, client }
    }

    /// The rows as lines, their columns separated by `|`.
    pub(crate) fn ask(&self, question: &str) -> String {
        use tokio_postgres::SimpleQueryMessage::Row;
        let answers = self.runtime.block_on(self.client.simple_query(question));
        let lines: Vec<String> = answers
            .unwrap_or_else(|error| panic!("{question}: {error:?}"))
            .iter()
            .filter_map(|answer| match answer {
                Row(row) => {
                    let columns = (0..row.len()).map(|at| row.get(at).unwrap_or_default());
                    Some(columns.collect::<Vec<_>>().join("|"))
                }
                _ => None,
            })
            .collect();
        lines.join("\n")
    }

    /// Waits until no statement of a killed program runs any more.
    pub(crate) fn settle(&self) {
        let busy = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                    AND pid <> pg_backend_pid() AND state <> 'idle'";
        let begun = Instant::now();
        while self.ask(busy) != "0" {
            assert!(begun.elapsed() < WAIT, "the database stays busy");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// The port of the database server of the tests.
pub(crate) fn server_port() -> u16 {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // The first database starts the server.
    let _db = runtime.block_on(kit_testdb::TestDb::new(&[]));
    let base = std::env::var("WALLET_DB_CONTAINER").unwrap_or_else(|_| "wallet-testdb".to_owned());
    let container = format!("{base}-{}", std::process::id());
    let output = Command::new("docker")
        .args(["port", &container, "5432/tcp"])
        .output()
        .unwrap();
    assert!(output.status.success(), "no port of {container}");
    let published = String::from_utf8(output.stdout).unwrap();
    let first = published.lines().next().unwrap();
    first.rsplit(':').next().unwrap().parse().unwrap()
}

/// Every `step`th of the numbers from 1 to `last`, the last one included; none for 0.
fn spread(last: usize, step: usize) -> Vec<usize> {
    if step == 0 || last == 0 {
        return Vec::new();
    }
    let mut picked: Vec<usize> = (1..=last).step_by(step).collect();
    if picked.last() != Some(&last) {
        picked.push(last);
    }
    picked
}

/// What one run with these stops finds.
pub(crate) fn one(subject: &dyn Subject, stops: &[Stop]) -> Vec<String> {
    Worker::new(subject).run(stops).findings
}

/// Runs a flow with the stops of this spread and tells what is wrong.
pub(crate) fn sweep(subject: &dyn Subject, how: Spread) -> Report {
    let first = Worker::new(subject).run(&[]);
    let report = Mutex::new(Report {
        findings: first.findings.clone(),
        boundaries: first.traces[0].len(),
        ..Report::default()
    });
    report.lock().unwrap().reached = first.traces[0].iter().cloned().collect();
    let count = first.traces[0].len();
    let baseline = first.outcome;
    let stop = |at, action| Stop { at, action };
    let mut runs: Vec<Vec<Stop>> = spread(count, how.single.max(usize::from(how.second > 0)))
        .into_iter()
        .map(|at| vec![stop(at, Action::Kill)])
        .collect();
    for at in spread(count, how.lost) {
        let services = subject.services();
        runs.extend(services.iter().map(|s| vec![stop(at, Action::Lose(*s))]));
    }
    let singles = all(subject, runs, how.first_only, &report, &baseline);
    let over = how.first_only && !report.lock().unwrap().findings.is_empty();
    if how.second > 0 && !over {
        let mut seconds = Vec::new();
        for (stops, traces) in singles {
            let [one] = stops.as_slice() else { continue };
            if one.action == Action::Kill {
                let recovery = traces.get(1).map_or(0, Vec::len);
                for at in spread(recovery, how.second) {
                    seconds.push(vec![*one, stop(at, Action::Kill)]);
                }
            }
        }
        seconds.sort_by_key(|run| (run[0].at, run[1].at));
        all(subject, seconds, how.first_only, &report, &baseline);
    }
    report.into_inner().unwrap()
}
