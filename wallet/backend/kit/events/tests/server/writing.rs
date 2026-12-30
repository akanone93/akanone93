// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Events stand if, and only if, their change stands, and are numbered without gaps.

use std::path::Path;

use kit_db::{Cause, Context, DbError, Tx, check_queries, unused_files};
use kit_events::{check_subscriptions, shared_checks, write};

use crate::harness::{context, migrated};
use crate::modules::{Other, Sample};
use crate::sample::SampleEvent::{Closed, Moved};
use crate::sample::{SampleEvent, effects, subject, write_events};

const NUMBERS: &str = "SELECT string_agg(sequence::text, ',' ORDER BY id) FROM sample.kit_outbox";

// Verifies: ARC-021, ARC-020.
#[tokio::test]
async fn an_event_stands_with_its_change_and_has_the_next_number() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let one = write_events(&mut ctx, subject(1), &[Moved(5), Moved(6)]).await;
    assert_eq!(one, Ok(vec![1, 2]));
    let failed = ctx.transaction(Cause::operation("sample.Move"), async |tx: &mut Tx<'_>| {
        write(tx, subject(1), &Moved(7)).await?;
        Err::<(), _>(DbError::LockOrder)
    });
    assert_eq!(failed.await, Err(DbError::LockOrder));
    assert_eq!(
        write_events(&mut ctx, subject(1), &[Closed]).await,
        Ok(vec![3])
    );
    assert_eq!(
        write_events(&mut ctx, subject(2), &[Closed]).await,
        Ok(vec![1])
    );
    assert_eq!(database.ask(NUMBERS), "1,2,3,1");
    let row = database.ask(
        "SELECT o.kind, o.data, encode(o.trace, 'hex'), c.op FROM sample.kit_outbox o
        JOIN kit.causes c ON c.id = o.cause_id WHERE o.sequence = 3",
    );
    let trace = "07".repeat(16);
    assert_eq!(
        row,
        format!("sample.closed.v1|{{\"amount\":0}}|{trace}|sample.Move")
    );
}

// Verifies: ARC-021.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writers_on_several_instances_leave_no_gap_and_no_double_number() {
    let database = migrated().await;
    let mut writers = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let kept = database.open("part_one");
        writers.spawn(async move {
            let mut ctx: Context = context(&kept);
            for _ in 0..15 {
                write_events(&mut ctx, subject(1), &[Moved(1)])
                    .await
                    .unwrap();
            }
        });
    }
    while let Some(result) = writers.join_next().await {
        result.unwrap();
    }
    let numbers = "SELECT count(*), min(sequence), max(sequence) FROM sample.kit_outbox";
    assert_eq!(database.ask(numbers), "60|1|60");
}

// Verifies: ARC-021, ARC-070.
#[tokio::test]
async fn the_database_refuses_events_that_do_not_fit() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    assert!(
        write_events(&mut ctx, subject(1), &[Moved(5)])
            .await
            .is_ok()
    );
    let add = "INSERT INTO sample.kit_outbox (kind, subject, sequence, trace, data)
        SELECT 'sample.moved.v1', subject, 1, trace, '{}' FROM sample.kit_outbox";
    let no_type = "INSERT INTO sample.kit_outbox (kind, subject, sequence, trace, data)
        SELECT 'sample.moved', subject, 2, trace, '{}' FROM sample.kit_outbox";
    let no_json = "INSERT INTO sample.kit_outbox (kind, subject, sequence, trace, data)
        SELECT 'sample.moved.v1', subject, 2, trace, 'text' FROM sample.kit_outbox";
    for (statement, code) in [
        (add, "23505"),
        (no_type, "23514"),
        (no_json, "23514"),
        ("UPDATE sample.kit_outbox SET data = '{}'", "WC003"),
        ("DELETE FROM sample.kit_outbox", "WC003"),
        ("UPDATE sample.kit_subjects SET sequence = 5", "WC003"),
        ("UPDATE sample.kit_subjects SET sequence = 0", "WC003"),
        ("DELETE FROM sample.kit_subjects", "42501"),
        ("UPDATE sample.kit_deliveries SET passed = 9", "23514"),
        ("DELETE FROM sample.kit_deliveries", "42501"),
    ] {
        let answer = database.as_module(&[statement]).unwrap_err();
        assert!(answer.contains(code), "{statement}: {answer}");
    }
    let name = ctx.transaction(Cause::operation("sample.Move"), async |tx: &mut Tx<'_>| {
        write(tx, "Ada Lovelace", &Moved(1)).await
    });
    let refused = name.await.unwrap_err();
    assert!(matches!(refused, DbError::Refused { .. }), "{refused:?}");
}

// Verifies: ARC-021, ARC-071.
#[tokio::test]
async fn the_database_and_the_envelope_know_the_same_subjects() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    for subject in [
        "00000000-0000-4000-8000-000000000021",
        "2026-12-01",
        "XAF:2026-12-01",
        "block:7",
    ] {
        let written = ctx.transaction(Cause::operation("sample.Move"), async |tx: &mut Tx<'_>| {
            write(tx, subject, &Moved(1)).await
        });
        assert!(written.await.is_ok(), "{subject}");
    }
    for subject in ["Ada:7", "xaf:2026-12-01", "+12025550147", "2025550147", ""] {
        let written = ctx.transaction(Cause::operation("sample.Move"), async |tx: &mut Tx<'_>| {
            write(tx, subject, &Moved(1)).await
        });
        assert!(written.await.is_err(), "{subject}");
    }
}

// Verifies: ARC-003, SCR-054.
#[tokio::test]
async fn the_queries_fit_the_migrated_database() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let every = [shared_checks::<Sample>(), shared_checks::<Other>()].concat();
    assert_eq!(check_queries(&mut ctx, &every).await.unwrap(), [""; 0]);
    let effects = effects::<Other>();
    assert_eq!(check_queries(&mut ctx, &effects).await.unwrap(), [""; 0]);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(unused_files(folder, "queries", &every).unwrap(), [""; 0]);
}

// Verifies: ARC-070.
#[test]
fn the_declaration_of_the_sample_has_no_finding() {
    assert_eq!(check_subscriptions::<SampleEvent>(), [""; 0]);
}

/// Stands for the crate with the generated events of every module.
mod kit_contract {
    pub(super) trait EventSet {
        const KINDS: &'static [&'static str];
        fn kind(&self) -> &'static str;
        fn data(&self) -> kit_events::Value;
    }
}

struct Generated;

impl kit_contract::EventSet for Generated {
    const KINDS: &'static [&'static str] = &["sample.moved.v1", "wrong.moved.v1"];

    fn kind(&self) -> &'static str {
        "sample.moved.v1"
    }

    fn data(&self) -> kit_events::Value {
        kit_events::Value::Null
    }
}

kit_events::published!(Generated: source = "samples", module = Sample, subscribers = [
    "other" => ["sample.moved.v1", "sample.gone.v1"],
    "other" => ["sample.moved.v1"],
]);

// Verifies: ARC-070.
#[test]
fn a_declaration_that_cannot_be_right_is_found() {
    assert_eq!(
        check_subscriptions::<Generated>(),
        [
            "wrong.moved.v1 is not of the module sample",
            "other wants sample.gone.v1, which does not exist",
            "other stands twice",
        ]
    );
    let event = Generated;
    assert_eq!(kit_events::Published::kind(&event), "sample.moved.v1");
    assert!(kit_events::Published::data(&event).is_null());
}
