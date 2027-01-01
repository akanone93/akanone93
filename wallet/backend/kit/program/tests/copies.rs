// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database whose second copy is away. The settings hold for the whole server, so this file
//! is a program of its own with one test.
#![allow(clippy::unwrap_used, reason = "a test fails loudly")]

use std::time::Duration;

use configuration::Storage;
use kit_db::{Cause, Context, DbError, Deadline, Digest, Principal, Request, Trace};
use kit_program::applied::{APPLIED_MIGRATION, copied};
use kit_record::{Journal, Kind, Op, RECORD_MIGRATION, Record};
use kit_testdb::{LIMITS, TestDb};

/// The sign-in of the program that holds `configuration`.
const PART: &str = "staff";

fn set(db: &TestDb, name: &str, value: &str) {
    db.psql(
        "postgres",
        &[&format!("ALTER SYSTEM SET {name} = '{value}'")],
    )
    .unwrap();
    db.psql("postgres", &["SELECT pg_reload_conf()"]).unwrap();
    for _ in 0..100 {
        if db.ask(&format!("SHOW {name}")) == value {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    unreachable!("the server takes the setting");
}

/// A change of a role waits for the second copy too, unless this one session does without.
fn role_set(db: &TestDb, change: &str) {
    db.psql("postgres", &["SET synchronous_commit = local", change])
        .unwrap();
}

async fn write(ctx: &mut Context) -> Result<(), DbError> {
    let journal = Journal::new("staff", [1; 16], Digest::new([9; 32])).unwrap();
    let cause = Cause::operation("config.Record");
    let work = ctx.transaction_boxed(cause, |tx| {
        Box::pin(async move {
            let record = Record::new(Kind::Call, Op::job("test.write"));
            journal.write(tx, Storage, &record).await
        })
    });
    work.await.map(drop)
}

// Verifies: QLT-030 (F). Fault: F-06.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_second_copy_no_change_is_told_as_done_and_reading_goes_on() {
    let own = [RECORD_MIGRATION, APPLIED_MIGRATION];
    let all = [&own[..], configuration::MIGRATIONS].concat();
    let db = TestDb::durable(&all).await;
    let limit = "SELECT kit.set_record_limit('config', 100, 200)";
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
        '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    db.psql("postgres", &["BEGIN", cause, limit, "COMMIT"])
        .unwrap();
    let count = || db.ask("SELECT count(*) FROM config.kit_records");
    let mut ctx = db.context(PART, "one");
    write(&mut ctx).await.unwrap();
    let before = count();

    // Each setting alone that would let a change count with one copy is found.
    assert_eq!(
        copied(&mut ctx, Storage).await,
        Ok(false),
        "no replica is set"
    );
    set(&db, "synchronous_standby_names", "away");
    assert_eq!(copied(&mut ctx, Storage).await, Ok(true));
    let role = db.ask("SELECT usename FROM pg_stat_activity WHERE usename LIKE '%staff%' LIMIT 1");
    for weak in ["local", "off", "remote_write"] {
        role_set(
            &db,
            &format!("ALTER ROLE {role} SET synchronous_commit = '{weak}'"),
        );
        let mut fresh = db.context(PART, "one");
        assert_eq!(copied(&mut fresh, Storage).await, Ok(false), "{weak}");
    }
    role_set(&db, &format!("ALTER ROLE {role} RESET synchronous_commit"));

    // The replica is away: nobody hears that the change is done, and nobody sees it.
    let connections = db.open(PART, LIMITS);
    let request = Request {
        trace: Trace::new([7; 16]),
        hash: Digest::new([8; 32]),
        principal: Principal::parse("one").unwrap(),
    };
    let soon = Deadline::after(Duration::from_secs(2));
    let mut ctx = Context::new(&connections, soon, request);
    let said = write(&mut ctx).await;
    assert!(
        matches!(said, Err(DbError::OutcomeUnknown { .. })),
        "{said:?}"
    );
    assert_eq!(count(), before);
    let mut reads = db.context(PART, "one");
    assert_eq!(
        copied(&mut reads, Storage).await,
        Ok(true),
        "reading goes on"
    );

    // With the copy there again the change stands, once.
    set(&db, "synchronous_standby_names", "");
    for _ in 0..100 {
        if count() != before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let after: i32 = count().parse().unwrap();
    assert_eq!(after, before.parse::<i32>().unwrap() + 1);
}
