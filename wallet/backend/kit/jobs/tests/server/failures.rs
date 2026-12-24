// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A job that fails waits longer each time and ends in the list for staff.

use std::time::Duration;

use kit_db::{Cause, Context, DbError, Reason, RowId};
use kit_jobs::{FailedJob, Ran, failed, repeat, repeat_all, report, settle};

use crate::harness::migrated;
use crate::modules::Sample;
use crate::sample::{
    Act, EFFECTS, JOBS, PLAN, Work, add_jobs, clock, run_next, set, settled, start,
};

const REFUSED: Reason = Reason::new("refused");

async fn list(ctx: &mut Context) -> Vec<FailedJob> {
    let rows = ctx
        .read(async |rx| failed(rx, Sample, None::<RowId>).await)
        .await;
    Result::<_, DbError>::unwrap(rows)
}

// Verifies: ARC-022.
#[tokio::test]
async fn each_delay_is_longer_and_the_last_attempt_ends_in_the_list() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    add_jobs(&mut ctx, &clock, &PLAN, &[1]).await;
    let work = Work::new(PLAN, &[Act::Refuse; 4]);
    let mut now = 0;
    for delay in [1000, 2000, 4000] {
        assert_eq!(
            run_next(&database, &clock, &work).await,
            Some(Ran::Again(REFUSED))
        );
        set(&clock, now + delay - 1);
        assert_eq!(run_next(&database, &clock, &work).await, None, "{delay}");
        now += delay;
        set(&clock, now);
    }
    let last = Ran::Failed {
        name: "sample.Work",
        reason: REFUSED,
    };
    assert_eq!(run_next(&database, &clock, &work).await, Some(last));
    set(&clock, 3_600_000_000);
    assert_eq!(run_next(&database, &clock, &work).await, None);
    let entries = list(&mut ctx).await;
    let [entry] = entries.as_slice() else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(
        (entry.name.as_str(), entry.key.as_str(), entry.attempts),
        ("sample.Work", "1", 4)
    );
    assert_eq!(entry.reason, "refused");

    let id = entry.id;
    let repeated = ctx
        .transaction(Cause::operation("sample.Repeat"), async |tx| {
            Ok::<_, DbError>((repeat(tx, Sample, id).await?, repeat(tx, Sample, id).await?))
        })
        .await;
    assert_eq!(repeated, Ok((true, false)));
    assert_eq!(run_next(&database, &clock, &work).await, Some(Ran::Done));
    assert_eq!(list(&mut ctx).await, []);
    assert_eq!(database.ask(EFFECTS), "1");
}

// Verifies: ARC-022.
#[tokio::test]
async fn a_hopeless_job_and_a_job_without_a_word_end_in_the_list() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    let once = PLAN.with_attempts(1);
    add_jobs(&mut ctx, &clock, &once, &[1]).await;
    let work = Work::new(once, &[Act::StopBefore]);
    let killed = start(&database, &clock, &work);
    work.there.notified().await;
    killed.abort();
    assert!(killed.await.unwrap_err().is_cancelled());
    settled(&database).await;
    set(&clock, 70_000);
    let silent = Ran::Failed {
        name: "sample.Work",
        reason: Reason::new("no_answer"),
    };
    assert_eq!(run_next(&database, &clock, &work).await, Some(silent));
    assert_eq!(work.seen().len(), 1, "it is not run beyond its attempts");

    add_jobs(&mut ctx, &clock, &PLAN, &[2]).await;
    let never = Work::new(PLAN, &[Act::Never]);
    let hopeless = Ran::Failed {
        name: "sample.Work",
        reason: REFUSED,
    };
    assert_eq!(run_next(&database, &clock, &never).await, Some(hopeless));
    assert_eq!(database.ask(JOBS), "1:failed:2:2,2:failed:1:1");

    let all = ctx
        .transaction(Cause::operation("sample.Repeat"), async |tx| {
            repeat_all(tx, Sample, "sample.Work").await
        })
        .await;
    assert_eq!(all, Ok::<_, DbError>(2));
    assert_eq!(list(&mut ctx).await, []);
}

// Verifies: ARC-022.
#[tokio::test]
async fn an_attempt_that_takes_too_long_is_ended() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    let short = PLAN.with_time(Duration::from_secs(2));
    add_jobs(&mut ctx, &clock, &short, &[1]).await;
    let work = Work::new(short, &[Act::Hang]);
    let cut = Ran::Again(Reason::new("no_answer"));
    assert_eq!(run_next(&database, &clock, &work).await, Some(cut));
    assert_eq!(database.ask(EFFECTS), "");
}

// Verifies: ARC-022.
#[tokio::test]
async fn a_settled_job_cannot_be_completed_and_a_reported_one_waits_for_staff() {
    let database = migrated().await;
    let (clock, mut ctx) = (clock(), database.context("part_one"));
    add_jobs(&mut ctx, &clock, &PLAN, &[1]).await;
    let work = Work::new(PLAN, &[Act::Pause]);
    let held = start(&database, &clock, &work);
    work.there.notified().await;
    let settled_twice = ctx
        .transaction(Cause::operation("sample.Drop"), async |tx| {
            let first = settle(tx, Sample, &PLAN, 1).await?;
            Ok::<_, DbError>((first, settle(tx, Sample, &PLAN, 1).await?))
        })
        .await;
    assert_eq!(settled_twice, Ok((true, false)));
    work.go.notify_one();
    assert_eq!(held.await.unwrap(), Ok(Some(Ran::Lost)));
    assert_eq!(database.ask(EFFECTS), "");

    let reported = ctx
        .transaction(Cause::operation("sample.Report"), async |tx| {
            let first = report(tx, Sample, &PLAN, 2, b"", REFUSED).await?;
            Ok::<_, DbError>((first, report(tx, Sample, &PLAN, 2, b"", REFUSED).await?))
        })
        .await;
    assert_eq!(reported, Ok((true, false)));
    assert_eq!(run_next(&database, &clock, &work).await, None);
    assert_eq!(list(&mut ctx).await.len(), 1);
}
