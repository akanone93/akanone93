// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a test may rely on: a database of its own, migrated, with the rights of the real one.
#![allow(clippy::unwrap_used, reason = "tests may stop")]

use kit_db::{Cause, DbError, Migration};
use kit_testdb::TestDb;

const THINGS: &[Migration] = &[Migration::new(
    10,
    "0010_things",
    "SELECT kit.add_module('things');
     SELECT kit.add_part('maker', '{things}', '{}');
     CREATE TABLE things.things (id uuid PRIMARY KEY, cause_id uuid NOT NULL);
     SELECT kit.keep('things.things', 'history');",
)];

kit_db::queries! {
    module = "things", list = ALL;
    /// Adds a thing.
    write AddThing = "tests/queries/add_thing.sql": (kit_db::RowId) -> ();
}

#[tokio::test(flavor = "multi_thread")]
async fn each_test_gets_a_migrated_database_of_its_own() {
    let one = TestDb::new(THINGS).await;
    let two = TestDb::new(THINGS).await;
    let mut ctx = one.context("maker", "worker");
    let checked = kit_db::check_queries(&mut ctx, ALL).await;
    assert_eq!(checked, Ok(vec![]));
    let added = ctx
        .transaction(Cause::operation("things.Add"), async |tx| {
            tx.run::<AddThing>((kit_db::RowId::new([1; 16]),)).await
        })
        .await;
    assert_eq!(added, Ok(1));
    assert_eq!(one.ask("SELECT count(*) FROM things.things"), "1");
    assert_eq!(two.ask("SELECT count(*) FROM things.things"), "0");
    let principal = one.ask("SELECT principal FROM kit.causes ORDER BY id DESC LIMIT 1");
    assert_eq!(principal, "worker");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_has_only_the_rights_of_its_modules() {
    let db = TestDb::new(THINGS).await;
    let refused = db.psql("maker", &["DELETE FROM things.things"]);
    assert!(refused.unwrap_err().contains("42501"), "no right by itself");
    let mut ctx = db.context("nobody", "worker");
    let read = ctx.read(async |_rx| Ok::<_, DbError>(())).await;
    assert_eq!(
        read,
        Err(DbError::NoRight),
        "an unknown part cannot sign in"
    );
}
