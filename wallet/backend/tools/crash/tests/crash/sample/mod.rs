// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample flow under test: its database, what must hold, and its runs.

pub(crate) mod doubles;
pub(crate) mod flow;

use std::collections::BTreeSet;

use kit_testdb::TestDb;

use crate::judge::{Run, Service};
use crate::sweep::{Ask, Spread, Stage, Subject, sweep};
use flow::Fault;

/// Constraints hold what protects the money; the test reads the rest.
const SCHEMA: &str = "CREATE SCHEMA sample;
CREATE TABLE sample.account (id int PRIMARY KEY, balance bigint NOT NULL,
    held bigint NOT NULL DEFAULT 0 CHECK (held >= 0), CHECK (balance >= held));
CREATE TABLE sample.payment (key text PRIMARY KEY, amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('received', 'recorded', 'completed', 'failed')),
    number text, holding boolean NOT NULL, told boolean NOT NULL DEFAULT false);
CREATE TABLE sample.journal (key text NOT NULL, amount bigint NOT NULL);
CREATE TABLE sample.step (seq serial PRIMARY KEY, key text NOT NULL, state text NOT NULL);
INSERT INTO sample.account (id, balance) VALUES (1, 1000);";

/// What must hold at every moment.
const ALWAYS: &str = "SELECT string_agg(what, '; ') FROM (
SELECT 'held differs from the holds (N-03)' AS what FROM sample.account
    WHERE held <> (SELECT coalesce(sum(amount), 0) FROM sample.payment WHERE holding)
UNION ALL SELECT 'an open payment holds nothing' FROM sample.payment
    WHERE state IN ('received', 'recorded') AND NOT holding
UNION ALL SELECT 'a final payment still holds money' FROM sample.payment
    WHERE state IN ('completed', 'failed') AND holding
UNION ALL SELECT 'journals do not fit the state (N-07)' FROM sample.payment AS p
    WHERE (p.state = 'completed') <>
        ((SELECT count(*) FROM sample.journal AS j WHERE j.key = p.key) = 1)
UNION ALL SELECT 'the balance is not that of the journals (N-01)' FROM sample.account
    WHERE balance <> 1000 - (SELECT coalesce(sum(amount), 0) FROM sample.journal)
UNION ALL SELECT 'a change of state that does not exist (N-05)' FROM (
    SELECT coalesce(lag(state) OVER (ORDER BY seq), '') AS was, state FROM sample.step) AS s
    WHERE (was, state) NOT IN (('', 'received'), ('received', 'recorded'),
        ('recorded', 'completed'), ('recorded', 'failed'))
) AS found";

const LEFT: &str = "SELECT concat_ws(' | ',
    (SELECT string_agg(concat_ws(' ', key, amount, state, number, holding, told), ',')
        FROM sample.payment),
    (SELECT concat_ws(' ', balance, held) FROM sample.account),
    (SELECT string_agg(concat_ws(' ', key, amount), ',') FROM sample.journal),
    (SELECT string_agg(state, ',' ORDER BY seq) FROM sample.step))";

pub(crate) struct Sample {
    pub(crate) fault: Fault,
    /// The connector refuses what it receives.
    pub(crate) refusing: bool,
    pub(crate) upstream: u16,
}

struct World {
    ask: Ask,
    name: String,
    /// Kept for as long as its database is asked.
    _db: TestDb,
    fault: Fault,
    refusing: bool,
}

impl Stage for World {
    fn orders(&self, start: usize, _: Option<&str>) -> (&'static str, String) {
        let words = format!("{} {:?} {start}", self.name, self.fault);
        ("sample", words)
    }

    fn settle(&self) {
        self.ask.settle();
    }

    fn wrong(&self, run: &Run) -> Vec<String> {
        let mut wrong = Vec::new();
        let found = self.ask.ask(ALWAYS);
        if !found.is_empty() {
            wrong.push(found);
        }
        // The record stands before the request leaves; a completed payment has its effect.
        let recorded = self.ask.ask(
            "SELECT string_agg(concat_ws(' ', number, state), ',') FROM sample.payment \
             WHERE number IS NOT NULL",
        );
        let recorded: Vec<(&str, &str)> = recorded
            .trim()
            .split(',')
            .filter_map(|one| one.split_once(' '))
            .collect();
        let memory = &run.memory;
        for number in memory.sent.keys() {
            if !recorded.iter().any(|(known, _)| known == number) {
                wrong.push(format!("an effect without its record: {number}"));
            }
        }
        for (number, state) in &recorded {
            let effect = memory.sent.contains_key(*number);
            if *state == "completed" && (!effect || self.refusing) {
                wrong.push(format!("completed without the effect: {number}"));
            }
            if *state == "failed" && effect && !self.refusing {
                wrong.push(format!("failed although the money left: {number}"));
            }
        }
        if !memory.unpermitted.is_empty() {
            wrong.push(format!("sent without its permit: {:?}", memory.unpermitted));
        }
        wrong
    }

    fn outcome(&self, run: &Run) -> String {
        let memory = &run.memory;
        format!(
            "{} | effects {:?} | permits {:?} | events {:?}",
            self.ask.ask(LEFT),
            memory.sent,
            memory.permits,
            memory.events
        )
    }
}

impl Subject for Sample {
    fn stage(&self, runtime: &tokio::runtime::Runtime) -> Box<dyn Stage> {
        let db = runtime.block_on(TestDb::new(&[]));
        db.psql("postgres", &[SCHEMA]).unwrap();
        let name = db.ask("SELECT current_database()").trim().to_owned();
        Box::new(World {
            ask: Ask::new(self.upstream, &name),
            _db: db,
            name,
            fault: self.fault,
            refusing: self.refusing,
        })
    }

    fn connector_refuses(&self) -> bool {
        self.refusing
    }

    fn upstream(&self) -> u16 {
        self.upstream
    }

    fn commits(&self) -> bool {
        false
    }

    fn services(&self) -> &'static [Service] {
        &[
            Service::Database,
            Service::Guard,
            Service::Connector,
            Service::Keys,
            Service::Pin,
        ]
    }
}

/// The lines of the sample flow at which a boundary is registered, read from its source: the
/// list of what must be run.
pub(crate) fn registered() -> BTreeSet<usize> {
    let lines = crash::scan(include_str!("flow.rs")).boundaries;
    lines.into_iter().collect()
}

pub(crate) fn lines(names: &BTreeSet<String>) -> BTreeSet<usize> {
    names
        .iter()
        .filter_map(|name| name.rsplit_once(' ')?.1.parse().ok())
        .collect()
}

/// The sample without a fault, in both answers of the connector.
fn sound(how: Spread, every: bool) {
    let upstream = crate::sweep::server_port();
    for refusing in [false, true] {
        let subject = Sample {
            fault: Fault::None,
            refusing,
            upstream,
        };
        let report = sweep(&subject, how);
        assert!(report.findings.is_empty(), "{}", report.findings.join("\n"));
        // A boundary without a run fails. The planted faults have boundaries of their own.
        let reached = lines(&report.reached);
        assert!(reached.is_subset(&registered()), "{reached:?}");
        if every {
            assert_eq!(lines(&report.stopped), reached, "a boundary without a run");
        }
        assert!(report.boundaries >= 15, "{}", report.boundaries);
        println!(
            "sample, refusing {refusing}: {} boundaries, {} runs",
            report.boundaries, report.runs
        );
    }
}

// Verifies: VER-050, VER-051. Example: VER-051/a.
#[test]
fn the_sample_flow_survives_a_kill_at_every_boundary() {
    let single = Spread {
        single: 1,
        lost: 0,
        second: 0,
        first_only: false,
    };
    sound(single, true);
}

// Verifies: VER-053.
#[test]
fn the_sample_flow_survives_second_stops_and_lost_services() {
    let spread = Spread {
        single: 0,
        lost: 3,
        second: 4,
        first_only: false,
    };
    sound(spread, false);
}

// Verifies: VER-051, VER-052, VER-053.
#[test]
#[ignore = "the full run: every boundary, every loss, every second stop"]
fn full_sample() {
    sound(Spread::FULL, true);
}

/// The test of the test: a planted fault that no run finds is a fault of the crash test. Each
/// has to be found for its own reason, not because a program merely failed.
fn found(fault: Fault, reason: &str) {
    let spread = Spread {
        first_only: true,
        ..Spread::FULL
    };
    found_by(fault, reason, spread);
}

fn found_by(fault: Fault, reason: &str, spread: Spread) {
    let subject = Sample {
        fault,
        refusing: fault == Fault::ForgottenRelease,
        upstream: crate::sweep::server_port(),
    };
    let report = sweep(&subject, spread);
    let found = report.findings.join("\n");
    assert!(found.contains(reason), "{fault:?} was not found: {found}");
}

// Verifies: VER-051.
#[test]
fn a_request_sent_before_it_is_recorded_is_found() {
    found(Fault::EffectBeforeRecord, "an effect without its record");
}

// Verifies: VER-051.
#[test]
fn a_record_of_success_without_the_effect_is_found() {
    found(Fault::RecordWithoutEffect, "completed without the effect");
}

// Verifies: VER-051.
#[test]
fn a_repeat_with_a_new_number_is_found() {
    found(
        Fault::RepeatWithNewNumber,
        "an effect without its record: n-k1-1",
    );
}

// Verifies: VER-051.
#[test]
fn held_money_that_is_never_released_is_found() {
    found(Fault::ForgottenRelease, "a final payment still holds money");
}

// Verifies: VER-053.
#[test]
fn a_wrong_order_in_the_recovery_is_found_by_the_second_stop() {
    found(
        Fault::WrongOrderAfterRecovery,
        "an open payment holds nothing",
    );
}

// Verifies: VER-053.
#[test]
fn a_lost_answer_taken_as_a_refusal_is_found() {
    // A loss before the request left is a finding of its own; all losses are run.
    let spread = Spread {
        second: 0,
        ..Spread::FULL
    };
    found_by(
        Fault::LostAnswerAsRefusal,
        "failed although the money left",
        spread,
    );
}

// Verifies: VER-052.
#[test]
fn a_planned_stop_that_no_run_reaches_fails_the_run() {
    let subject = Sample {
        fault: Fault::None,
        refusing: false,
        upstream: crate::sweep::server_port(),
    };
    let stop = crate::judge::Stop {
        at: 999,
        action: crate::judge::Action::Kill,
    };
    let findings = crate::sweep::one(&subject, &[stop]);
    let found = findings.join("\n");
    assert!(found.contains("no run of the boundary"), "{found}");
}
