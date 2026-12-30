// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules of the table of jobs stand in the database.

use std::path::Path;

use kit_db::{check_queries, unused_files};
use kit_jobs::{Ran, Runner, shared_checks};

use crate::harness::migrated;
use crate::modules::{Other, Sample};
use crate::sample::{JOBS, PLAN, Work, add_jobs, clock, effects, run_next};

// Verifies: ARC-022, ARC-040.
#[tokio::test]
async fn the_module_cannot_lose_change_or_reopen_a_job() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    add_jobs(&mut ctx, &clock, &PLAN, &[1, 2]).await;
    let work = Work::new(PLAN, &[]);
    assert_eq!(run_next(&database, &clock, &work).await, Some(Ran::Done));
    let before = database.ask(JOBS);
    for attack in [
        "DELETE FROM sample.kit_jobs WHERE key = '1'",
        "DELETE FROM sample.kit_jobs WHERE key = '2'",
        "UPDATE sample.kit_jobs SET state = 'open', ended_at = NULL WHERE key = '1'",
        "UPDATE sample.kit_jobs SET fence = fence - 1 WHERE key = '2'",
        "UPDATE sample.kit_jobs SET content = '\\x01' WHERE key = '2'",
        "UPDATE sample.kit_jobs SET key = '3' WHERE key = '2'",
        "UPDATE sample.kit_jobs SET name = 'sample.Else' WHERE key = '2'",
    ] {
        let refused = database.as_module(&[attack]).unwrap_err();
        assert!(refused.contains("WC003"), "{attack}: {refused}");
    }
    let truncated = database.as_module(&["TRUNCATE sample.kit_jobs"]);
    assert!(truncated.unwrap_err().contains("42501"));
    let again = "INSERT INTO sample.kit_jobs (name, key, content, trace, due_at)
        VALUES ('sample.Work', '1', '', '\\x00000000000000000000000000000001', now())";
    assert!(database.as_module(&[again]).unwrap_err().contains("23505"));
    let foreign = database.psql("part_two", &["SELECT count(*) FROM sample.kit_jobs"]);
    assert!(foreign.unwrap_err().contains("42501"));
    assert_eq!(database.ask(JOBS), before);
}

// Verifies: ARC-022.
#[tokio::test]
async fn only_jobs_done_for_seven_days_are_removed() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    add_jobs(&mut ctx, &clock, &PLAN, &[1, 2]).await;
    let work = Work::new(PLAN, &[]);
    assert_eq!(run_next(&database, &clock, &work).await, Some(Ran::Done));
    let old = "INSERT INTO sample.kit_jobs
        (name, key, content, trace, due_at, state, ended_at)
        VALUES ('sample.Work', '9', '', '\\x00000000000000000000000000000001', now(), 'done',
            now() - interval '8 days')";
    database.as_module(&[old]).unwrap();
    let database_one = database.open("part_one");
    let runner = Runner::new(Sample, &database_one, clock.as_ref(), &[]);
    assert_eq!(runner.forget_past().await, Ok(1));
    assert_eq!(runner.forget_past().await, Ok(0));
    let left = "SELECT string_agg(key, ',' ORDER BY key) FROM sample.kit_jobs";
    assert_eq!(database.ask(left), "1,2");
}

// Verifies: ARC-022.
#[tokio::test]
async fn every_query_of_the_jobs_is_right_for_each_module() {
    let database = migrated().await;
    let every = [
        shared_checks::<Sample>(),
        shared_checks::<Other>(),
        effects::<Sample>(),
    ]
    .concat();
    let mut ctx = database.context("part_one");
    assert_eq!(check_queries(&mut ctx, &every).await.unwrap(), [""; 0]);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(unused_files(folder, "queries", &every).unwrap(), [""; 0]);
}
