// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The set-up of a database: refused names, databases of others, and changes that do not hold.

use kit_db::DbError;
use kit_db::install::{self, Statement};
use kit_db::types::ToSql;

use kit_db::Config;

use crate::harness::{TestDb, empty};

const NONE: &[&(dyn ToSql + Sync)] = &[];

fn config(db: &TestDb<'_>) -> Config {
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(db.port())
        .user("postgres")
        .dbname(&db.name);
    config
}

fn text(text: &'static str) -> Statement<'static> {
    Statement { text, values: NONE }
}

// Verifies: SCR-054.
#[tokio::test]
async fn only_a_plain_name_reaches_the_statement_that_creates_a_database() {
    let (db, _held) = empty().await;
    for name in ["", "1a", "A", "a b", "a;drop", "a\"b", "ä", &"a".repeat(64)] {
        let done = install::database(config(&db), "SELECT 1", name, async || ()).await;
        assert_eq!(done, Err(DbError::NotAllowed), "{name}");
    }
}

#[tokio::test]
async fn a_database_of_somebody_else_is_not_taken_over() {
    let (db, _held) = empty().await;
    let done = install::database(config(&db), "SELECT 1", "postgres", async || {
        panic!("no work is done")
    });
    assert_eq!(done.await, Ok(None));
}

#[tokio::test]
async fn a_change_that_does_not_hold_leaves_nothing() {
    let (db, _held) = empty().await;
    let made = || text("CREATE TABLE public.installed (one int)");
    let change = async |steps: &[Statement<'_>], holds| {
        install::change(config(&db), "BEGIN", steps, text(holds)).await
    };
    let there = "SELECT to_regclass('public.installed') IS NOT NULL";
    assert_eq!(change(&[made()], "SELECT false").await, Ok(false));
    assert_eq!(change(&[], there).await, Ok(false));
    // A step that fails takes the one before it with it.
    assert!(change(&[made(), text("SELECT 1/0")], there).await.is_err());
    assert_eq!(change(&[], there).await, Ok(false));
    assert_eq!(change(&[made()], there).await, Ok(true));
}
