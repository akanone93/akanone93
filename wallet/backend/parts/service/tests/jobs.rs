// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every job of every module of this program runs once in the running program, as the role of
//! the module and with the settings of a release, and none of them fails.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::format_collect,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::collections::BTreeSet;
use std::time::Duration;

use harness::{CAUSE, HOUSE, Installation, Running};
use kit_contract::Module;
use kit_db::Migration;
use kit_request::Part;
use kit_testdb::TestDb;

struct Runs {
    db: TestDb,
    installation: Installation,
    _watch: Running,
    _child: Running,
}

impl Runs {
    /// The names of the jobs that failed.
    fn failed(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.installation.folder.join("log")).unwrap();
        let failed = log.lines().filter(|line| line.contains("job_failed"));
        let name = |line: &str| {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            line["about"].as_str().unwrap().to_owned()
        };
        failed.map(name).collect()
    }
}

async fn start(module: Module, schema: &str, own: &[Migration]) -> Runs {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.iter().chain(own).copied().collect();
    let db = TestDb::new(&all).await;
    let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
    db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
        .unwrap();
    let binary = env!("CARGO_BIN_EXE_service");
    let installation = Installation::new(&db, module, binary, HOUSE).await;
    let folder = installation.folder.join("watch");
    let (watch, orders, key) = watch::serve(&db, &folder, &installation.authority);
    std::fs::write(installation.folder.join("keys/watch"), key).unwrap();
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{before}watch.address = {orders}\n")).unwrap();
    let child = installation.start();
    Runs {
        db,
        installation,
        _watch: watch,
        _child: child,
    }
}

const MODULES: &[(Module, &str, &[Migration])] = &[
    (Module::Accounts, "accounts", accounts::MIGRATIONS),
    (Module::Transfers, "transfer", transfers::MIGRATIONS),
    (Module::Payments, "payment", payments::MIGRATIONS),
    (Module::Cards, "cards", cards::MIGRATIONS),
    (Module::Lending, "lending", lending::MIGRATIONS),
    (Module::Savings, "savings", savings::MIGRATIONS),
    (Module::Agents, "agents", agents::MIGRATIONS),
    (Module::Merchants, "merchants", merchants::MIGRATIONS),
    (Module::Business, "business", business::MIGRATIONS),
    (Module::Marketplace, "market", marketplace::MIGRATIONS),
    (Module::Insights, "insight", insights::MIGRATIONS),
    (Module::Onboarding, "onboarding", onboarding::MIGRATIONS),
    (Module::Operations, "operations", operations::MIGRATIONS),
    (Module::Reach, "reach", reach::MIGRATIONS),
    (Module::Migration, "migration", migration::MIGRATIONS),
    (Module::Reporting, "report", reporting::MIGRATIONS),
    (Module::Support, "support", support::MIGRATIONS),
    (Module::Trust, "trust", trust::MIGRATIONS),
];

/// Jobs that rightly fail here, where no other program runs: each asks for something that is not
/// there, and its alarm says so. Every other job has to do its work.
const WITHOUT: [(Module, &str, &str); 8] = [
    (Module::Accounts, "begin_monthly", "papers (FWA-18)"),
    (Module::Accounts, "expire_papers", "papers (FWA-18)"),
    (Module::Accounts, "make_papers", "papers (FWA-18)"),
    (Module::Lending, "day_end", "the document of its products"),
    (Module::Lending, "tidy", "the document of its products"),
    (Module::Marketplace, "report_points_value", "the ledger"),
    (Module::Operations, "send_probe", "the probe (CR-0014)"),
    (Module::Reporting, "run_due", "the ledger"),
];

// Verifies: ARC-107.
#[tokio::test(flavor = "multi_thread")]
async fn no_job_of_any_module_fails_on_a_fresh_installation() {
    let mut failed = BTreeSet::new();
    for group in MODULES.chunks(4) {
        let mut running = Vec::new();
        for (module, schema, own) in group {
            running.push((module, start(*module, schema, own).await));
        }
        // The jobs begin once the orders of the watch are known, at most 5 s after the start.
        tokio::time::sleep(Duration::from_secs(12)).await;
        for (module, runs) in &running {
            failed.extend(runs.failed().iter().map(|job| format!("{module:?} {job}")));
        }
    }
    let expected = WITHOUT.map(|(module, job, _)| format!("{module:?} {job}"));
    assert_eq!(failed, BTreeSet::from(expected));
}

// The control of the test above: what a job cannot read shows as a failure in this time.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_cannot_work_says_so() {
    let runs = start(Module::Trust, "trust", trust::MIGRATIONS).await;
    runs.db
        .psql("postgres", &["ALTER TABLE trust.stop_step RENAME TO gone"])
        .unwrap();
    for _ in 0..120 {
        if runs.failed().iter().any(|job| job == "resume") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the job said nothing");
}

/// The queue of staff takes an item from the owner of its queue, once for an ID.
// Verifies: ARC-036.
#[tokio::test(flavor = "multi_thread")]
async fn the_queue_of_staff_takes_an_item_only_from_its_owner_and_once() {
    let runs = start(Module::Operations, "operations", operations::MIGRATIONS).await;
    let (db, installation) = (&runs.db, &runs.installation);
    let item = |kind: &str, subject: &str| {
        let item = serde_json::json!({"item": {"id": "agent_review:one", "kind": kind,
            "subjectId": subject, "priority": "QUEUE_PRIORITY_NORMAL", "reasonCode": "visit_due"}});
        item.to_string()
    };
    let (outlet, other) = (
        "agt_01jv000000e00800000000000a",
        "agt_01jv000000e00800000000000b",
    );
    let kind = "QUEUE_KIND_AGENT_REVIEW";
    let at = ("wallet.v1.OpsService", "StaffQueue.Put");
    let put = async |by: Module, last: u8, body: String| {
        let key = format!("00000000-0000-7000-8000-0000000000{last:02}");
        let key = [("wallet-key", key.as_str())];
        let from = Part::home(by).unwrap();
        let answer = installation.ask_with(from, Some(by), at, &key, body.as_bytes());
        answer.await.unwrap().status
    };
    // Nothing changes before the orders of the watch are known, at most 5 s after the start.
    for _ in 0..40_u8 {
        if put(Module::Agents, 1, item(kind, outlet)).await != 503 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // The same under the same key and under another one.
    assert_eq!(put(Module::Agents, 1, item(kind, outlet)).await, 200);
    assert_eq!(put(Module::Agents, 2, item(kind, outlet)).await, 200);
    // Another subject under the same ID, the queue of another owner, and no caller of it.
    assert_eq!(put(Module::Agents, 3, item(kind, other)).await, 400);
    let foreign = item("QUEUE_KIND_MERCHANT_REVIEW", outlet);
    assert_eq!(put(Module::Agents, 4, foreign).await, 403);
    assert_eq!(put(Module::Reporting, 5, item(kind, outlet)).await, 403);
    let kept = "SELECT string_agg(concat(id, ' ', subject_id), ',') FROM operations.item";
    assert_eq!(db.ask(kept), format!("agent_review:one {outlet}"));
}
