// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tables that only grow, and rows that may pass.

use kit_db::{Cause, DbError, Tx};

use crate::harness::{id, migrated};
use crate::sample::{AddItem, AddKey, AddMove, RemoveKey};

const CHANGE: Cause = Cause::operation("sample.Change");

// Verifies: ARC-028.
#[tokio::test]
async fn history_can_only_grow_for_every_role() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let add = async |tx: &mut Tx<'_>| {
        tx.run::<AddItem>((id(1), "a", 1)).await?;
        tx.run::<AddMove>((id(5), id(1), 1)).await
    };
    assert_eq!(ctx.transaction(CHANGE, add).await, Ok(1));
    let refused = [
        "UPDATE sample.moves SET amount = 2",
        "DELETE FROM sample.moves",
        "TRUNCATE sample.moves",
        "MERGE INTO sample.moves m USING sample.items i ON i.id = m.item_id WHEN MATCHED THEN DELETE",
        "DELETE FROM sample.items",
        "TRUNCATE sample.items CASCADE",
        "TRUNCATE sample.keys",
        "UPDATE kit.causes SET op = 'a.b'",
        "DELETE FROM kit.causes",
        "TRUNCATE kit.causes",
        "UPDATE kit.changes SET added = 0",
        "DELETE FROM kit.changes",
        "TRUNCATE kit.changes",
        "DELETE FROM kit.migrations",
    ];
    for statement in refused {
        let by_owner = database.psql("wallet_owner", &[statement]).unwrap_err();
        assert!(by_owner.contains("WC003"), "{statement}: {by_owner}");
        // The mode in which ordinary triggers are silent, as the administrator of the server.
        let silent = ["SET session_replication_role = replica", statement];
        let by_administrator = database.psql("postgres", &silent).unwrap_err();
        assert!(
            by_administrator.contains("WC003"),
            "{statement}: {by_administrator}"
        );
    }
    let by_module = [
        "SET ROLE sample_write",
        "UPDATE sample.moves SET amount = 2",
    ];
    assert!(
        database
            .psql("part_one", &by_module)
            .unwrap_err()
            .contains("42501")
    );
    assert_eq!(database.ask("SELECT sum(amount) FROM sample.moves"), "1");
}

// Verifies: ARC-028.
#[tokio::test]
async fn rows_that_pass_can_be_removed_under_a_cause() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let result = ctx
        .transaction(CHANGE, async |tx| {
            tx.run::<AddKey>((id(1),)).await?;
            tx.run::<RemoveKey>((id(1),)).await
        })
        .await;
    assert_eq!(result, Ok::<_, DbError>(1));
    assert_eq!(database.ask("SELECT count(*) FROM sample.keys"), "0");
}
