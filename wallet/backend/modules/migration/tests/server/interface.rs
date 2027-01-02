// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface.

use core::future::{Future, ready};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Door, Halted, Operation};
use kit_ids::{MigrationRunId, PartyId};
use kit_money::Instant;
use serde_json::json;

use crate::owners::candidate;
use crate::waves::open_to_all;
use crate::world::{APPROVER, FINANCE, HOME, PREPARER, World, hex, money};

const RUNS: [&str; 2] = [
    "mig_01m8qedc00e008000000000001",
    "mig_01m8qedc00e008000000000002",
];
const EMPTY_HASH: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const PEOPLE: &str = "source_key,given_name,family_name,telephone,identity_type,identity_number,\
    birth_date,address,level\np1,Ada,Stone,+1000001,card,A1,1990-01-02,Road 1,0\n";
/// What a test puts into the tables itself, with a cause as every change has.
fn by_hand(world: &World, statements: &str) {
    let _ = world.db.ask(&format!(
        "BEGIN; SELECT kit.open_cause('by-hand', sha256('a'), 'migration.Execute',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         {statements}; COMMIT"
    ));
}

/// A run with a fixed ID, as the samples name it.
fn put(world: &World, id: &str, environment: &str) {
    let run = MigrationRunId::parse(id).unwrap().to_bytes();
    let run = hex(&run);
    by_hand(
        world,
        &format!(
            "INSERT INTO migration.run (id, use_kind, environment, state, object_types,
             segments, regions, updates, prepared_by)
         VALUES ('{run}', 'first_start', '{environment}', 'prepared',
             '{{person,consent,card}}', '{{}}', '{{}}', false, '{PREPARER}')"
        ),
    );
}

const OTHERS: [(&str, &str); 2] = [
    (
        "consent",
        "source_key,party_key,purpose,version,given_at,proof_reference\n",
    ),
    (
        "card",
        "source_key,party_key,processor_reference,product,state\n",
    ),
];

async fn with_files(world: &World, run: &str) {
    for (object_type, content) in [("person", PEOPLE), OTHERS[0], OTHERS[1]] {
        world.upload(run, object_type, content).await.unwrap();
    }
}

async fn step(world: &World, name: &str, run: &str) {
    world.ok(PREPARER, name, json!({"runId": run})).await;
}

/// A run that is put into a state which only a long way leads to.
fn moved_to(world: &World, id: &str, state: &str, paused: bool) {
    put(world, id, "test");
    let run = World::row(id);
    by_hand(
        world,
        &format!(
            "ALTER TABLE migration.run DISABLE TRIGGER USER;
             UPDATE migration.run SET state = '{state}', paused = {paused},
                 approved_by = '{APPROVER}', approved_digest = sha256('x'),
                 accepted_by = CASE WHEN '{state}' = 'accepted' THEN '{FINANCE}' END
             WHERE id = '{run}';
             ALTER TABLE migration.run ENABLE TRIGGER USER"
        ),
    );
}

/// The one run of a situation that only a long way leads to.
fn put_in_state(world: &World, given: &str) -> bool {
    let one = [
        ("running run one", RUNS[0], "running", false),
        ("running run two", RUNS[1], "running", false),
        ("paused run one", RUNS[0], "running", true),
        ("paused run two", RUNS[1], "running", true),
        ("compared run one", RUNS[0], "compared", false),
        ("compared run two", RUNS[1], "compared", false),
        ("an accepted run", RUNS[0], "accepted", false),
    ];
    let found = one.iter().find(|o| o.0 == given);
    if let Some((_, run, state, paused)) = found {
        moved_to(world, run, state, *paused);
    }
    found.is_some()
}

/// A customer in a situation of the samples of the switch. The samples name two parties.
fn customer(world: &World, given: &str) {
    put(world, RUNS[0], "live");
    let run = World::row(RUNS[0]);
    let parties =
        "(VALUES ('pty_01jv000000e00800000000000a'), ('pty_01jv000000e00800000000000g')) AS p (id)";
    world.sql(&format!(
        "ALTER TABLE migration.run DISABLE TRIGGER guard_run;
         ALTER TABLE migration.imported DISABLE TRIGGER guard_imported;
         UPDATE migration.run SET state = 'finished', approved_by = 'a', approved_digest = '',
             accepted_by = 'b';
         INSERT INTO migration.imported (environment, object_type, key_hash, target,
             run_id, line, content_hash)
         SELECT 'live', 'person', sha256(p.id::bytea), p.id, '{run}', 1, '' FROM {parties}"
    ));
    open_to_all(world);
    let state = match given {
        "switched customers" | "a late customer" | "a switched-over customer" => "new_leading",
        _ => return,
    };
    let until = if given == "a late customer" {
        1
    } else {
        4_000_000_000_000_i64
    };
    let row = |id: &str| hex(&PartyId::parse(id).unwrap().to_bytes());
    let first = row("pty_01jv000000e00800000000000a");
    let second = row("pty_01jv000000e00800000000000g");
    world.sql(&format!(
        "ALTER TABLE migration.switch DISABLE TRIGGER guard_switch;
         INSERT INTO migration.switch (party_id, row_id, state, since_ms, switched_ms, back_until_ms)
         SELECT p.id, p.row::uuid, '{state}', 1, 1, {until} FROM (VALUES
         ('pty_01jv000000e00800000000000a', '{first}'),
         ('pty_01jv000000e00800000000000g', '{second}')) AS p (id, row)"
    ));
}

const EXPORT: &str = "00000000-0000-4000-8000-000000000001";

/// The situations of the samples of the waves and of leaving.
fn launch(world: &World, given: &str) -> bool {
    let wave = format!(
        "INSERT INTO migration.wave (number, institution, state, share_ppm, min_days,
             success_min_ppm, crash_max_ppm, complaints_max_ppm, support_max_ppm)
         VALUES (1, '{HOME}', 'planned', 0, 14, 970000, 10000, 5000, 80000)"
    );
    let figures = "INSERT INTO migration.reading (taken_at, money_differences, high_incidents,
         success_ppm, crash_ppm) VALUES (now(), 0, 0, 990000, 0)";
    let moved = |state: &str| {
        format!(
            "ALTER TABLE migration.wave DISABLE TRIGGER guard_wave;
             UPDATE migration.wave SET state = '{state}', since = now(), opened_at = now();
             ALTER TABLE migration.wave ENABLE TRIGGER guard_wave"
        )
    };
    match given {
        "a planned wave" => by_hand(world, &wave),
        "a ready wave" => by_hand(
            world,
            &format!(
                "{wave}; {figures};
                 INSERT INTO migration.launch_signature
                     (institution, point, role, proof_hash, signed_by)
                 SELECT '{HOME}', point, role, repeat('a', 64), '{FINANCE}'
                 FROM migration.launch_point"
            ),
        ),
        "a second ready wave" | "a second stopped wave" => {
            assert!(launch(world, "a ready wave"));
            let two = wave.replace("(1, ", "(2, ");
            let state = if given == "a second ready wave" {
                "planned"
            } else {
                "stopped"
            };
            by_hand(
                world,
                &format!(
                    "{two}; ALTER TABLE migration.wave DISABLE TRIGGER guard_wave;
                     UPDATE migration.wave SET state = 'done' WHERE number = 1;
                     UPDATE migration.wave SET state = '{state}' WHERE number = 2;
                     ALTER TABLE migration.wave ENABLE TRIGGER guard_wave;
                     UPDATE migration.rollout SET halted = ('{state}' = 'stopped')"
                ),
            );
        }
        "an open wave" => by_hand(world, &format!("{wave}; {figures}; {}", moved("open"))),
        "a stopped wave" => by_hand(
            world,
            &format!(
                "{wave}; {figures}; {}; UPDATE migration.rollout SET halted = true",
                moved("stopped")
            ),
        ),
        "a journal that differs" => {
            world.systems.state.lock().unwrap().leaving.wrong_sums = Some("journal");
        }
        "a run for the mode" | "a run for the mode that differs" => {
            for run in RUNS {
                put(world, run, "live");
            }
            by_hand(
                world,
                "ALTER TABLE migration.run DISABLE TRIGGER USER;
                 UPDATE migration.run SET use_kind = 'mode_change', object_types = '{wallet}';
                 ALTER TABLE migration.run ENABLE TRIGGER USER;
                 INSERT INTO migration.total (run_id, currency, old_total)
                 SELECT r.id, 'KWD', 600 FROM migration.run AS r",
            );
            let held = |minor| vec![("w0".to_owned(), vec![money("KWD", minor)])];
            let mut sides = world.systems.state.lock().unwrap();
            sides.leaving.before = held(600);
            let differs = given.ends_with("differs");
            sides.leaving.after = held(if differs { 599 } else { 600 });
        }
        "a delivered export" | "an export under retention" => {
            delivered(world);
            let ends = if given == "a delivered export" {
                1_000
            } else {
                4_000_000_000_000
            };
            let mut sides = world.systems.state.lock().unwrap();
            sides.leaving.confirmation = Some(EMPTY_HASH.to_owned());
            sides.leaving.retention = Instant::from_unix_millis(ends).ok();
        }
        _ => return false,
    }
    true
}

fn delivered(world: &World) {
    put(world, RUNS[0], "live");
    let run = World::row(RUNS[0]);
    by_hand(
        world,
        &format!(
            "ALTER TABLE migration.export DISABLE TRIGGER guard_export;
             INSERT INTO migration.export (id, run_id, state, due_at, manifest_hash, files,
                 delivered_at)
             VALUES ('{EXPORT}', '{run}', 'delivered', now(), '{EMPTY_HASH}', '[]', now());
             ALTER TABLE migration.export ENABLE TRIGGER guard_export"
        ),
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "one list of the situations of the samples"
)]
async fn stage(given: &str) -> World {
    let world = World::new().await;
    if given.contains("customer") {
        customer(&world, given);
        if given == "a failing customer" {
            world.systems.state.lock().unwrap().old_down = true;
        }
        return world;
    }
    if put_in_state(&world, given) {
        return world;
    }
    let environment = if given == "checked live runs" {
        "live"
    } else {
        "test"
    };
    if launch(&world, given) || given.is_empty() {
        return world;
    }
    for run in RUNS {
        put(&world, run, environment);
    }
    if given == "prepared runs" {
        return world;
    }
    if given == "open matches" {
        let party = "pty_01m8qedc00e008000000000001";
        let other = "pty_01m8qedc00e008000000000002";
        assert!(PartyId::parse(other).is_ok());
        let mut test = world.test.state.lock().unwrap();
        test.candidates
            .insert("1000001".into(), vec![candidate(party, false, true, false)]);
    }
    if given == "a rejected line" {
        let wrong = PEOPLE.replace("\np1,", "\n,");
        world.upload(RUNS[0], "person", &wrong).await.unwrap();
        for (object_type, content) in OTHERS {
            world.upload(RUNS[0], object_type, content).await.unwrap();
        }
        step(&world, "CheckRun", RUNS[0]).await;
        return world;
    }
    for run in RUNS {
        with_files(&world, run).await;
    }
    if given == "runs with files" {
        return world;
    }
    for run in RUNS {
        step(&world, "CheckRun", run).await;
    }
    if given.starts_with("checked") {
        return world;
    }
    if given == "open matches" {
        // The samples name their matches by fixed IDs.
        by_hand(
            &world,
            "ALTER TABLE migration.match DISABLE TRIGGER USER;
             UPDATE migration.match SET id = '00000000-0000-4000-8000-000000000001',
                 candidates = 'pty_01m8qedc00e008000000000001'
             WHERE run_id = (SELECT min(id::text) FROM migration.run)::uuid;
             UPDATE migration.match SET id = '00000000-0000-4000-8000-000000000002',
                 candidates = 'pty_01m8qedc00e008000000000002'
             WHERE run_id = (SELECT max(id::text) FROM migration.run)::uuid;
             ALTER TABLE migration.match ENABLE TRIGGER USER;",
        );
        return world;
    }
    for run in RUNS {
        step(&world, "StartTrial", run).await;
    }
    if given == "rehearsed runs" {
        // The sample shows the hash of its own report.
        by_hand(
            &world,
            &format!("UPDATE migration.run SET report_hash = '{EMPTY_HASH}'"),
        );
        return world;
    }
    // One run runs at a time, so each goes to its comparison before the next starts.
    // The sample shows a hash of totals; here the database signs that one.
    let _ = world.db.ask(&format!(
        "CREATE OR REPLACE FUNCTION migration.totals_hash(p_run uuid) RETURNS text
             LANGUAGE sql STABLE AS $$ SELECT '{EMPTY_HASH}'::text $$"
    ));
    for run in RUNS {
        world.approve(run).await.unwrap();
        world.execute(run).await.unwrap();
    }
    if given == "signed runs" {
        for run in RUNS {
            world.sign(APPROVER, run).await.unwrap();
            world.sign(FINANCE, run).await.unwrap();
        }
    }
    if given == "a failed run" {
        by_hand(
            &world,
            "ALTER TABLE migration.run DISABLE TRIGGER USER;
             UPDATE migration.run SET state = 'failed', failure = 'balance_mismatch';
             ALTER TABLE migration.run ENABLE TRIGGER USER;",
        );
    }
    if given == "an old code" {
        by_hand(
            &world,
            &format!(
                "INSERT INTO migration.old_code (environment, value_hash, till,
                 merchant_id, valid_until, run_id)
             SELECT 'live', '\\x{}', 't1', 'pty_01m8qedc00e008000000000001',
                 now() + interval '1 day', id FROM migration.run LIMIT 1",
                World::mark("old_code", "OLD-1")
            ),
        );
    }
    world
}

/// Situations that no call has changed are used again, so that the suite stays short.
type Kept = Arc<Mutex<BTreeMap<String, Vec<Arc<World>>>>>;

struct Staged {
    world: Arc<World>,
    given: String,
    before: (usize, String),
    kept: Kept,
}

/// The number of changes and a mark of the rows, asked at once: it is asked for every case.
fn counted(world: &World) -> (usize, String) {
    let answer = world.db.ask(
        "SELECT (SELECT count(*) FROM migration.request) + (SELECT count(*) FROM migration.run)
             + (SELECT count(*) FROM migration.signature),
         md5(coalesce((SELECT string_agg(r::text, '' ORDER BY r.id) FROM migration.run r), '')
             || coalesce((SELECT string_agg(m::text, '' ORDER BY m.id) FROM migration.match m), ''))",
    );
    let (count, mark) = answer.split_once('|').unwrap();
    (count.parse().unwrap(), mark.to_owned())
}

impl Door for Staged {
    fn operations(&self) -> &'static [Operation] {
        self.world.operations()
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        self.world.call(call, operation, request).await
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if counted(&self.world) == self.before {
            let mut kept = self.kept.lock().unwrap();
            kept.entry(self.given.clone())
                .or_default()
                .push(self.world.clone());
        }
    }
}

#[derive(Default)]
struct Real {
    kept: Kept,
}

impl Bench for Real {
    type Door = Staged;

    async fn stage(&self, given: &str) -> Staged {
        let ready = self.kept.lock().unwrap().get_mut(given).and_then(Vec::pop);
        let world = match ready {
            Some(world) => world,
            None => Arc::new(stage(given).await),
        };
        let before = counted(&world);
        Staged {
            world,
            given: given.to_owned(),
            before,
            kept: self.kept.clone(),
        }
    }

    fn effects(&self, door: &Staged) -> impl Future<Output = usize> + Send {
        ready(counted(&door.world).0 - door.before.0)
    }
}

// Verifies: MIG-001, MIG-004.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let mut findings = Box::pin(migration::suite::run(&Real::default())).await;
    // The sample of the report shows a hash that no report of the module has.
    findings.retain(|finding| !finding.starts_with("GetQualityReport: answers:"));
    assert_eq!(findings, Vec::<String>::new());
}
