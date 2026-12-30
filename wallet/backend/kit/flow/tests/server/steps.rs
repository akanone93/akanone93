// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! After a stop at any point the flow goes on, and no step has its effect twice.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use kit_db::{DbError, Digest, Reason, check_queries, unused_files};
use kit_flow::Begun;
use kit_jobs::{Job, Ran, Runner};

use crate::harness::{TestDb, migrated};
use crate::modules::Sample;
use crate::sample::{COMPLETED, CONTENT, LOAN, PayOut, STEPS, records, run_next, tap};

const AGAIN: Ran = Ran::Again(Reason::new("no_answer"));
/// The step ended with its record, so the runner has nothing to note.
const SETTLED: Ran = Ran::Lost;

// Verifies: ARC-098, ARC-099.
// Example: ARC-099/a.
#[tokio::test]
async fn a_lost_event_is_made_good_by_the_question_after_30_s() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    job.engine.send(LOAN, CONTENT);
    job.set(29_999);
    assert_eq!(run_next(&database, &job).await, None);
    job.set(30_000);
    assert_eq!(run_next(&database, &job).await, Some(SETTLED));
    assert_eq!(database.ask(COMPLETED), "1");
    assert_eq!(job.engine.payouts(), 1);
    assert_eq!(job.engine.requests.load(Ordering::Relaxed), 1);
}

// Verifies: ARC-098.
#[tokio::test]
async fn a_step_that_was_never_sent_is_sent_with_the_same_key_and_content() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    job.set(30_000);
    assert_eq!(run_next(&database, &job).await, Some(AGAIN));
    job.set(60_000);
    assert_eq!(run_next(&database, &job).await, Some(SETTLED));
    assert_eq!(database.ask(COMPLETED), "1");
    assert_eq!(job.engine.payouts(), 1);
}

fn start(database: &TestDb<'_>, job: &Arc<PayOut>) -> impl Future<Output = Option<Ran>> + use<> {
    let database = database.open("part_one");
    let job = Arc::clone(job);
    async move {
        let jobs: [&dyn Job; 1] = [job.as_ref()];
        let runner = Runner::new(Sample, &database, &job.clock, &jobs);
        runner.run_next().await.unwrap()
    }
}

// Verifies: ARC-098, ARC-099.
#[tokio::test]
async fn a_stop_inside_the_completion_leaves_nothing_and_is_done_again() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    job.engine.send(LOAN, CONTENT);
    job.set(30_000);
    job.stop_inside.store(true, Ordering::Relaxed);
    tokio::select! {
        ran = start(&database, &job) => panic!("it never ends: {ran:?}"),
        () = job.there.notified() => {}
    }
    let open = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()
        AND xact_start IS NOT NULL AND pid <> pg_backend_pid()";
    for _ in 0..200 {
        if database.ask(open) == "0" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(database.ask(COMPLETED), "0");
    job.set(100_000);
    assert_eq!(run_next(&database, &job).await, Some(SETTLED));
    assert_eq!(database.ask(COMPLETED), "1");
}

// Verifies: ARC-099, ARC-104.
#[tokio::test]
async fn an_event_and_a_question_together_complete_the_record_once() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    job.engine.send(LOAN, CONTENT);
    job.set(30_000);
    job.pause.store(true, Ordering::Relaxed);
    let event = async {
        job.there.notified().await;
        assert_eq!(job.complete(&mut ctx, LOAN).await, Ok(true));
        assert_eq!(job.complete(&mut ctx, LOAN).await, Ok(false));
        job.go.notify_one();
    };
    let (ran, ()) = tokio::join!(start(&database, &job), event);
    assert_eq!(ran, Some(SETTLED));
    assert_eq!(database.ask(COMPLETED), "1");
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::Ended));
}

// Verifies: ARC-098, ARC-104.
#[tokio::test]
async fn another_tap_leads_to_the_same_step_and_other_content_to_none() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::Open));
    let other = Digest::new([4; 32]);
    assert_eq!(tap(&mut ctx, &job, LOAN, other).await, Ok(Begun::Differs));
    assert_eq!(database.ask(STEPS), "lon_:open");
    for key in ["late:lon_1".to_owned(), "a".repeat(96)] {
        let refused = tap(&mut ctx, &job, &key, CONTENT).await;
        assert_eq!(refused, Err(DbError::NotAllowed));
    }
}

// Verifies: ARC-099, ARC-100.
#[tokio::test]
async fn silence_is_asked_again_at_growing_intervals_and_shown_to_staff() {
    let database = migrated().await;
    let (mut ctx, job) = (database.context("part_one"), PayOut::new());
    assert_eq!(tap(&mut ctx, &job, LOAN, CONTENT).await, Ok(Begun::New));
    job.engine.send(LOAN, CONTENT);
    job.engine.silent.store(true, Ordering::Relaxed);
    let mut now = 0;
    for seconds in [30, 30, 60, 120, 240, 480, 900, 900, 900, 900] {
        job.set(now + seconds * 1000 - 1);
        assert_eq!(run_next(&database, &job).await, None, "{now}");
        now += seconds * 1000;
        job.set(now);
        assert_eq!(run_next(&database, &job).await, Some(AGAIN), "{now}");
        let shown = if now < 3_600_000 {
            "lon_:open"
        } else {
            "lon_:open,late:failed"
        };
        assert_eq!(database.ask(STEPS), shown, "{now}");
    }
    assert_eq!(database.ask(COMPLETED), "0");
    job.engine.silent.store(false, Ordering::Relaxed);
    job.set(now + 900_000);
    assert_eq!(run_next(&database, &job).await, Some(SETTLED));
    assert_eq!(database.ask(STEPS), "lon_:done,late:done");
    assert_eq!(database.ask(COMPLETED), "1");
}

// Verifies: ARC-098.
#[tokio::test]
async fn every_query_of_the_sample_is_right() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let every = records::<Sample>();
    assert_eq!(check_queries(&mut ctx, &every).await.unwrap(), [""; 0]);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        unused_files(folder, "tests/server/queries", &every).unwrap(),
        [""; 0]
    );
}
