// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The runner of migrations and what it refuses.

use kit_db::{DbError, KIT_MIGRATIONS, Migration};

use crate::harness::{SAMPLE, empty};

fn finding(result: Result<usize, DbError>) -> String {
    match result {
        Err(DbError::Migration { finding, .. }) => finding,
        other => panic!("not refused: {other:?}"),
    }
}

fn with(more: &[Migration]) -> Vec<Migration> {
    [KIT_MIGRATIONS, more].concat()
}

// Verifies: ARC-003, ARC-028, PRF-011.
#[tokio::test]
async fn migrations_run_once_each_with_a_cause() {
    let (database, _alone) = empty().await;
    let mut ctx = database.context("wallet_owner");
    let all = KIT_MIGRATIONS.len() + 1;
    assert_eq!(ctx.migrate(&with(&[SAMPLE])).await, Ok(all));
    assert_eq!(ctx.migrate(&with(&[SAMPLE])).await, Ok(0));
    let causes = "SELECT count(DISTINCT c.id), min(c.op), max(c.op), min(c.part), max(c.part)
        FROM kit.migrations m JOIN kit.causes c ON c.id = m.cause_id";
    assert_eq!(
        database.ask(causes),
        format!("{all}|kit.Migrate|kit.Migrate|wallet_owner|wallet_owner")
    );
    let public = "SELECT has_database_privilege('part_two', current_database(), 'CONNECT'),
        has_database_privilege('sample_write', current_database(), 'CONNECT, TEMP')";
    assert_eq!(database.ask(public), "t|f");
}

// Verifies: ARC-028.
// Verifies: ARC-026.
#[tokio::test]
async fn an_applied_migration_is_never_replaced_or_passed() {
    let (database, _alone) = empty().await;
    let mut ctx = database.context("wallet_owner");
    let later = Migration::new(11, "0011_later", "SELECT 1;");
    let all = KIT_MIGRATIONS.len() + 1;
    assert_eq!(ctx.migrate(&with(&[later])).await, Ok(all));

    let edited = Migration::new(11, "0011_later", "SELECT 2;");
    let differs = "the applied file is unknown here or differs";
    assert_eq!(finding(ctx.migrate(&with(&[edited])).await), differs);
    assert_eq!(finding(ctx.migrate(KIT_MIGRATIONS).await), differs);
    let passed = "comes after a later one that is applied";
    assert_eq!(finding(ctx.migrate(&with(&[SAMPLE, later])).await), passed);
}

/// A migration and what the runner says about it.
const GAPS: &[(&str, &str)] = &[
    (
        "CREATE TABLE sample.gap (id uuid, cause_id uuid NOT NULL);",
        "not kept: sample.gap",
    ),
    (
        "CREATE TABLE sample.gap (id uuid, cause_id uuid); SELECT kit.keep('sample.gap', 'state');",
        "no cause_id: sample.gap",
    ),
    (
        "ALTER TABLE sample.items DISABLE TRIGGER kit_z_cause;",
        "not kept: sample.items",
    ),
    (
        "ALTER TABLE sample.items ENABLE TRIGGER kit_added;",
        "not kept: sample.items",
    ),
    (
        "ALTER TABLE kit.causes DISABLE TRIGGER kit_refused;",
        "may be changed: kit.causes",
    ),
    (
        "GRANT UPDATE ON sample.moves TO sample_write;",
        "right: UPDATE on sample.moves for sample_write",
    ),
    (
        "GRANT DELETE ON sample.items TO sample_write;",
        "right: DELETE on sample.items for sample_write",
    ),
    (
        "GRANT INSERT ON sample.moves TO sample_read;",
        "right: INSERT on sample.moves for sample_read",
    ),
    (
        "GRANT SELECT ON sample.items TO other_read;",
        "right: SELECT on sample.items for other_read",
    ),
    (
        "GRANT SELECT ON sample.items TO PUBLIC;",
        "right: SELECT on sample.items for PUBLIC",
    ),
    (
        "GRANT SELECT ON sample.items TO part_one;",
        "right: SELECT on sample.items for part_one",
    ),
    (
        "GRANT SELECT ON kit.causes TO sample_read;",
        "right: SELECT on kit.causes for sample_read",
    ),
    (
        "GRANT UPDATE (amount) ON sample.moves TO sample_write;",
        "right on a column: sample.moves",
    ),
    (
        "GRANT USAGE ON SCHEMA sample TO other_write;",
        "right: USAGE on schema sample for other_write",
    ),
    (
        "GRANT CREATE ON SCHEMA sample TO sample_write;",
        "right: CREATE on schema sample for sample_write",
    ),
    (
        "GRANT EXECUTE ON FUNCTION sample.fail_with(text) TO PUBLIC;",
        "right on function sample.fail_with(text) for PUBLIC",
    ),
    (
        "ALTER FUNCTION sample.fail_with(text) SECURITY DEFINER;",
        "function with foreign rights: sample.fail_with(text)",
    ),
    (
        "CREATE VIEW sample.all_other AS SELECT id FROM other.items;",
        "view with foreign rights: sample.all_other",
    ),
    (
        "CREATE MATERIALIZED VIEW sample.copy AS SELECT id FROM sample.items;",
        "kind not allowed: sample.copy",
    ),
    ("CREATE SCHEMA hidden;", "not a module: hidden"),
    ("ALTER ROLE sample_write CREATEDB;", "code 42501"),
    (
        "CREATE TABLE sample.gap (id uuid); COMMIT;",
        "would end its own transaction",
    ),
    ("SELECT kit.add_module('kit');", "code 23514"),
    (
        "SELECT kit.add_part('wallet_owner', '{}', '{}');",
        "code 42602",
    ),
    ("UPDATE kit.migrations SET name = 'x';", "code WC003"),
];

// Verifies: ARC-003, ARC-028, PRF-011.
#[tokio::test]
async fn a_migration_that_opens_a_gap_changes_nothing() {
    let (database, _alone) = empty().await;
    let mut ctx = database.context("wallet_owner");
    let all = KIT_MIGRATIONS.len() + 1;
    assert_eq!(ctx.migrate(&with(&[SAMPLE])).await, Ok(all));
    let before = database.ask("SELECT count(*) FROM pg_class");
    for (sql, expected) in GAPS {
        let gap = Migration::new(11, "0011_gap", sql);
        assert_eq!(
            finding(ctx.migrate(&with(&[SAMPLE, gap])).await),
            *expected,
            "{sql}"
        );
    }
    assert_eq!(database.ask("SELECT count(*) FROM pg_class"), before);
    assert_eq!(database.ask("SELECT max(number) FROM kit.migrations"), "10");
}

// Verifies: ARC-003.
#[tokio::test]
async fn a_part_cannot_run_migrations() {
    let (database, _alone) = empty().await;
    let mut ctx = database.context("part_one");
    assert_eq!(finding(ctx.migrate(KIT_MIGRATIONS).await), "code 42501");
}

// Verifies: ARC-003, ARC-028 (F). Fault: F-37.
#[tokio::test]
async fn an_interrupted_migration_leaves_nothing_and_the_next_start_goes_on() {
    const SLOW: Migration = Migration::new(
        11,
        "0011_slow",
        "CREATE TABLE sample.slow (id uuid PRIMARY KEY, cause_id uuid NOT NULL);
         SELECT kit.keep('sample.slow', 'history');
         SELECT pg_sleep(2);",
    );
    let (database, _alone) = empty().await;
    let mut before = database.context("wallet_owner");
    before.migrate(&with(&[SAMPLE])).await.unwrap();
    let all = with(&[SAMPLE, SLOW]);
    let mut first = database.context("wallet_owner");
    let stopped = async {
        // Ends the process of the migration on the server, in the middle of its work.
        for _ in 0..100 {
            let ended = database.ask(
                "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
                 WHERE datname = current_database() AND pid <> pg_backend_pid()
                    AND wait_event = 'PgSleep'",
            );
            if ended != "0" {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        false
    };
    let (broken, stopped) = tokio::join!(first.migrate(&all), stopped);
    assert!(stopped);
    assert!(broken.is_err(), "{broken:?}");
    let there = "SELECT to_regclass('sample.slow') IS NOT NULL,
        EXISTS (SELECT FROM kit.migrations WHERE number = 11)";
    assert_eq!(database.ask(there), "f|f");
    // The old version still finds its database as it knows it.
    let mut old = database.context("wallet_owner");
    assert_eq!(old.migrate(&with(&[SAMPLE])).await, Ok(0));
    // Two starts at once: one of them does the work, and the other waits for it.
    let (mut one, mut two) = (
        database.context("wallet_owner"),
        database.context("wallet_owner"),
    );
    let (one, two) = tokio::join!(one.migrate(&all), two.migrate(&all));
    assert!(matches!((one.unwrap(), two.unwrap()), (0, 1) | (1, 0)));
    assert_eq!(database.ask(there), "t|t");
}
