// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The object of somebody else and one that does not exist: the same answer for the same work,
//! when the holder is a condition of the index (`SCR-051`).
#![allow(clippy::unwrap_used)]

use kit_db::Migration;
use kit_errors::GeneralError;
use kit_request::found;
use kit_testdb::TestDb;

const MIGRATIONS: &[Migration] = &[Migration::new(
    10,
    "0010_things",
    "SELECT kit.add_module('vouchers');
     SELECT kit.add_part('maker', '{vouchers}', '{}');
     CREATE TABLE vouchers.items (holder int NOT NULL, id int NOT NULL, cause_id uuid NOT NULL,
         PRIMARY KEY (holder, id));
     SELECT kit.keep('vouchers.items', 'history');",
)];

// Verifies: SCR-051. Example: SCR-051/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_object_costs_and_answers_what_a_missing_one_does() {
    let db = TestDb::new(MIGRATIONS).await;
    let plan = |holder: u32, id: u32| {
        let question = format!(
            "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF, TIMING OFF, SUMMARY OFF) \
             SELECT id FROM vouchers.items WHERE holder = {holder} AND id = {id}"
        );
        let statements = [
            "SET enable_seqscan = off",
            "SET enable_bitmapscan = off",
            &question,
        ];
        let shown = db.psql("postgres", &statements).unwrap();
        // The values of the question stand in the plan; the work is what remains.
        shown.replace(&format!("(holder = {holder}) AND (id = {id})"), "(..)")
    };
    let added = db.ask(
        "DO $$ BEGIN
             PERFORM kit.open_cause('t-1', decode(repeat('00', 32), 'hex'), 'vouchers.Add',
                 decode(repeat('00', 16), 'hex'), decode(repeat('00', 32), 'hex'), 'test',
                 NULL, NULL);
             INSERT INTO vouchers.items (holder, id) VALUES (1, 1), (2, 2);
         END $$",
    );
    assert_eq!(added, "");
    let (_warm, foreign, missing) = (plan(1, 2), plan(1, 2), plan(1, 9));
    assert_eq!(foreign, missing);
    assert!(foreign.contains("actual rows=0"), "{foreign}");
    assert_eq!(found::<u32>(None), Err(GeneralError::NotFound));
}
