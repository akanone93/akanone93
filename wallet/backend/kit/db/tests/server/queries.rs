// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Schemas, roles and checked queries.

use std::path::Path;

use kit_db::{Cause, DbError, RowId, check_queries, unused_files};

use crate::harness::{context, id, migrated};
use crate::sample::tools::TOOL_QUERIES;
use crate::sample::{AddItem, FindItem, FindOther, OTHER_QUERIES, SAMPLE_QUERIES};

mod refused {
    use kit_db::RowId;

    kit_db::queries! {
        module = "other", list = REFUSED;
        /// Reads the table of another module.
        read ForeignSchema = "tests/server/refused/foreign_schema.sql": (RowId) -> (i64);
        /// Changes the table of another module.
        write ForeignWrite = "tests/server/refused/foreign_write.sql": (RowId) -> ();
        /// Names a column that does not exist.
        read WrongName = "tests/server/refused/wrong_name.sql": (RowId) -> (i64);
        /// Declares another type of parameter.
        read WrongParameter = "tests/server/refused/wrong_parameter.sql": (i64) -> (i64);
        /// Declares another type of column.
        read WrongColumn = "tests/server/refused/wrong_column.sql": (RowId) -> (i64);
        /// Has no limit.
        read NoLimit = "tests/server/refused/no_limit.sql": () -> (i64);
        /// Holds two statements.
        write TwoStatements = "tests/server/refused/two_statements.sql": () -> ();
    }

    pub(crate) mod history {
        use kit_db::RowId;

        kit_db::queries! {
            module = "sample", list = HISTORY;
            /// Changes a line of history.
            write ChangeHistory = "tests/server/refused/change_history.sql": (RowId) -> ();
        }
    }
}

// Verifies: SCR-054, ARC-003.
#[tokio::test]
async fn the_queries_of_a_module_fit_the_migrated_database() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    assert_eq!(check_queries(&mut ctx, SAMPLE_QUERIES).await, Ok(vec![]));
    assert_eq!(check_queries(&mut ctx, OTHER_QUERIES).await, Ok(vec![]));
    let every = [SAMPLE_QUERIES, OTHER_QUERIES, TOOL_QUERIES].concat();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        unused_files(folder, "tests/server/queries", &every).unwrap(),
        [""; 0]
    );
    let unused = unused_files(folder, "tests/server/queries", OTHER_QUERIES).unwrap();
    assert_eq!(unused.len(), 12);
}

// Verifies: SCR-054, ARC-003.
#[tokio::test]
async fn a_query_that_does_not_fit_the_database_or_the_rules_is_found() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let findings = check_queries(&mut ctx, refused::REFUSED).await.unwrap();
    assert_eq!(
        findings,
        [
            "ForeignSchema: permission denied for schema sample",
            "ForeignWrite: permission denied for schema sample",
            "WrongName: column \"amounts\" does not exist",
            "WrongParameter: parameters are [Uuid]",
            "WrongColumn: columns are [Uuid]",
            "NoLimit: has no limit",
            "TwoStatements: is more than one statement, or ends with a semicolon",
            "TwoStatements: cannot insert multiple commands into a prepared statement",
        ]
    );
    let findings = check_queries(&mut ctx, refused::history::HISTORY)
        .await
        .unwrap();
    assert_eq!(
        findings,
        ["ChangeHistory: permission denied for table moves"]
    );
}

// Verifies: ARC-003.
#[tokio::test]
async fn a_module_cannot_reach_the_schema_of_another_module() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let read = ctx
        .read(async |rx| rx.optional::<refused::ForeignSchema>((id(1),)).await)
        .await;
    assert_eq!(read, Err(DbError::NoRight));
    let cause = Cause::operation("other.Reach");
    let write = ctx
        .transaction(cause, async |tx| {
            tx.run::<refused::ForeignWrite>((id(1),)).await
        })
        .await;
    assert_eq!(write, Err(DbError::NoRight));
}

// Verifies: ARC-003.
#[tokio::test]
async fn a_part_can_take_only_the_roles_of_its_modules() {
    let database = migrated().await;
    let mut two = database.context("part_two");
    let add = async |tx: &mut kit_db::Tx<'_>| tx.run::<AddItem>((id(1), "a", 1)).await;
    let refused = two.transaction(Cause::operation("sample.Add"), add).await;
    assert_eq!(refused, Err(DbError::NoRight));
    let own = two
        .read(async |rx| rx.optional::<FindOther>((id(1),)).await)
        .await;
    assert_eq!(own, Ok::<_, DbError>(None));

    let mut reader = database.context("part_reader");
    let refused = reader
        .transaction(Cause::operation("sample.Add"), add)
        .await;
    assert_eq!(refused, Err(DbError::NoRight));
    let read = reader
        .read(async |rx| rx.optional::<FindItem>((id(1),)).await)
        .await;
    assert_eq!(read, Ok::<Option<(String, i64, RowId)>, DbError>(None));
}

// Verifies: ARC-003.
#[tokio::test]
async fn a_sign_in_by_hand_gets_no_more_than_its_modules() {
    let database = migrated().await;
    let refused = |user: &str, statements: &[&str], code: &str| {
        let answer = database.psql(user, statements).unwrap_err();
        assert!(answer.contains(code), "{user} {statements:?}: {answer}");
    };
    refused("part_one", &["SELECT id FROM sample.items"], "42501");
    refused("part_two", &["SET ROLE sample_read"], "42501");
    refused("part_reader", &["SET ROLE sample_write"], "42501");
    refused(
        "part_one",
        &["SET ROLE other_write", "SELECT id FROM sample.items"],
        "42501",
    );
    refused(
        "part_one",
        &[
            "SET ROLE sample_read",
            "INSERT INTO sample.keys (id) VALUES (uuidv7())",
        ],
        "42501",
    );
    refused(
        "part_one",
        &[
            "SET ROLE sample_write",
            "CREATE TABLE sample.mine (id uuid)",
        ],
        "42501",
    );
    refused(
        "part_one",
        &["SET ROLE sample_write", "TRUNCATE sample.keys"],
        "42501",
    );
    refused(
        "part_one",
        &[
            "SET ROLE sample_write",
            "ALTER TABLE sample.items DISABLE TRIGGER ALL",
        ],
        "42501",
    );
    refused("part_one", &["SET ROLE wallet_owner"], "42501");
    refused("part_one", &["SET ROLE wallet_cause"], "42501");
    refused(
        "part_one",
        &["SET session_replication_role = replica"],
        "42501",
    );
    refused("sample_write", &["SELECT 1"], "not permitted to log in");
}

// Verifies: ARC-003, SCR-054.
#[test]
fn only_this_crate_uses_the_library_of_the_database() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut manifests = 0;
    for group in ["kit", "tools", "modules", "parts", "connectors", "fakes"] {
        let Ok(crates) = std::fs::read_dir(backend.join(group)) else {
            continue;
        };
        for folder in crates {
            let folder = folder.unwrap().path();
            let Ok(manifest) = std::fs::read_to_string(folder.join("Cargo.toml")) else {
                continue;
            };
            manifests += 1;
            let direct = ["tokio-postgres", "deadpool-postgres", "postgres-protocol"]
                .iter()
                .any(|library| manifest.lines().any(|line| line.starts_with(library)));
            assert_eq!(direct, folder.ends_with("kit/db"), "{}", folder.display());
        }
    }
    assert!(manifests >= 9);
}

// Verifies: ARC-003.
#[tokio::test]
async fn reading_and_writing_use_the_role_of_the_statement_each_time() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut ctx = context(&kept);
    let result = ctx
        .transaction(Cause::operation("sample.Add"), async |tx| {
            tx.run::<AddItem>((id(1), "a", 5)).await?;
            let other = tx.optional::<FindOther>((id(1),)).await?;
            let own = tx.optional::<FindItem>((id(1),)).await?;
            Ok::<_, DbError>((other, own.map(|(label, amount, _)| (label, amount))))
        })
        .await;
    assert_eq!(result, Ok((None, Some(("a".to_owned(), 5)))));
}
