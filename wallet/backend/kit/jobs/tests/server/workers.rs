// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One job has one worker, also with several at once, and a lost worker is replaced.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use kit_jobs::{Ran, Step, Tasks, repeat_until};

use crate::harness::migrated;
use crate::sample::{
    Act, EFFECTS, JOBS, PLAN, Work, add_jobs, clock, run_next, set, settled, start,
};

/// How long the taker of a job with [`PLAN`] keeps it: its time and 10 s.
const LEASE: i64 = 70_000;

// Verifies: ARC-022.
#[tokio::test]
async fn a_job_added_twice_is_one_job_and_is_done_once() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    assert_eq!(
        add_jobs(&mut ctx, &clock, &PLAN, &[1, 1]).await,
        [true, false]
    );
    let work = Work::new(PLAN, &[]);
    assert_eq!(run_next(&database, &clock, &work).await, Some(Ran::Done));
    assert_eq!(add_jobs(&mut ctx, &clock, &PLAN, &[1]).await, [false]);
    assert_eq!(run_next(&database, &clock, &work).await, None);
    assert_eq!(database.ask(EFFECTS), "1");
    assert_eq!(database.ask(JOBS), "1:done:1:1");
}

// Verifies: ARC-022, ARC-040.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn several_instances_at_once_carry_out_each_job_once() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    let keys: Vec<i64> = (1..=40).collect();
    add_jobs(&mut ctx, &clock, &PLAN, &keys).await;
    let work = Work::new(PLAN, &[]);
    let mut tasks = Tasks::new();
    for _ in 0..4 {
        let database = Arc::new(database.open("part_one"));
        let (clock, work) = (Arc::clone(&clock), Arc::clone(&work));
        let step = move || {
            let database = Arc::clone(&database);
            let (clock, work) = (Arc::clone(&clock), Arc::clone(&work));
            async move {
                let jobs: [&dyn kit_jobs::Job; 1] = [work.as_ref()];
                let runner =
                    kit_jobs::Runner::new(crate::modules::Sample, &database, clock.as_ref(), &jobs);
                match runner.run_next().await.unwrap() {
                    Some(ran) => {
                        assert_eq!(ran, Ran::Done);
                        Step::Busy
                    }
                    None => Step::Idle,
                }
            }
        };
        tasks.start(repeat_until(
            tasks.stopping(),
            Duration::from_millis(10),
            step,
        ));
    }
    let done = "SELECT count(*) FROM sample.kit_jobs WHERE state = 'done'";
    for _ in 0..600 {
        if database.ask(done) == "40" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        tasks.end(Duration::from_secs(30)).await,
        kit_jobs::Ended::Finished
    );
    let runs = work.seen();
    assert_eq!(runs.len(), 40, "no job was taken twice");
    let keys: BTreeSet<&str> = runs.iter().map(|(key, _, _)| key.as_str()).collect();
    assert_eq!(keys.len(), 40);
    let count = "SELECT count(*) || ':' || count(DISTINCT amount) FROM sample.items";
    assert_eq!(database.ask(count), "40:40");
}

// Verifies: ARC-022, ARC-040.
#[tokio::test]
async fn the_job_of_a_killed_worker_is_taken_over_after_its_lease() {
    for (act, committed) in [
        (Act::StopBefore, false),
        (Act::StopInside, false),
        (Act::StopAfter, true),
    ] {
        let database = migrated().await;
        let (clock, mut ctx) = (clock(), database.context("part_one"));
        add_jobs(&mut ctx, &clock, &PLAN, &[1]).await;
        let work = Work::new(PLAN, &[act]);
        let killed = start(&database, &clock, &work);
        work.there.notified().await;
        assert_eq!(run_next(&database, &clock, &work).await, None, "{act:?}");
        killed.abort();
        assert!(killed.await.unwrap_err().is_cancelled());
        settled(&database).await;
        set(&clock, LEASE - 1);
        assert_eq!(run_next(&database, &clock, &work).await, None, "{act:?}");
        set(&clock, LEASE);
        let next = run_next(&database, &clock, &work).await;
        if committed {
            assert_eq!(next, None, "{act:?}");
            assert_eq!(database.ask(JOBS), "1:done:1:1");
        } else {
            assert_eq!(next, Some(Ran::Done), "{act:?}");
            assert_eq!(database.ask(JOBS), "1:done:2:2");
        }
        assert_eq!(database.ask(EFFECTS), "1", "{act:?}");
    }
}

// Verifies: ARC-040.
#[tokio::test]
async fn a_former_holder_that_comes_back_has_no_effect() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    add_jobs(&mut ctx, &clock, &PLAN, &[1]).await;
    let work = Work::new(PLAN, &[Act::Pause]);
    let slow = start(&database, &clock, &work);
    work.there.notified().await;
    set(&clock, LEASE);
    assert_eq!(run_next(&database, &clock, &work).await, Some(Ran::Done));
    work.go.notify_one();
    assert_eq!(slow.await.unwrap(), Ok(Some(Ran::Lost)));
    assert_eq!(database.ask(EFFECTS), "1");
    assert_eq!(database.ask(JOBS), "1:done:2:2");
    assert_eq!(
        work.seen(),
        [("1".to_owned(), 1, 1), ("1".to_owned(), 2, 2)]
    );
}
