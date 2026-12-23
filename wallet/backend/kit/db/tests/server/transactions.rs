// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transactions, repeats, the order of locks, time-outs and tables that only grow.

use std::future::pending;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use kit_db::{Cause, Constraint, Context, DbError, Deadline, Limits, RowId, Tx};
use tokio::sync::{Barrier, Notify};

use crate::harness::{LIMITS, TestDb, context, id, migrated, request};
use crate::sample::tools::{FailWith, RestFor};
use crate::sample::{AddItem, AddKey, AddMove, ChangeItem, FindItem, LockItems, RemoveKey};

const CHANGE: Cause = Cause::operation("sample.Change");

async fn amount(ctx: &mut Context, key: RowId) -> Option<i64> {
    let row = ctx
        .read(async |rx| rx.optional::<FindItem>((key,)).await)
        .await;
    Result::<_, DbError>::unwrap(row).map(|(_, amount, _)| amount)
}

async fn add_items(ctx: &mut Context, numbers: &[u8]) {
    let add = async |tx: &mut Tx<'_>| {
        for number in numbers {
            tx.run::<AddItem>((id(*number), &format!("item {number}"), 1000))
                .await?;
        }
        Ok::<_, DbError>(())
    };
    ctx.transaction(CHANGE, add).await.unwrap();
}

fn everything(database: &TestDb<'_>) -> String {
    database.ask(
        "SELECT (SELECT count(*) FROM sample.items), (SELECT count(*) FROM sample.moves),
            (SELECT count(*) FROM kit.causes WHERE op <> 'kit.Migrate')",
    )
}

// Verifies: ARC-020.
#[tokio::test]
async fn an_error_of_the_work_takes_everything_back() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let result: Result<(), DbError> = ctx
        .transaction(CHANGE, async |tx| {
            tx.run::<AddItem>((id(1), "a", 1)).await?;
            Err(DbError::LockOrder)
        })
        .await;
    assert_eq!(result, Err(DbError::LockOrder));
    assert_eq!(everything(&database), "0|0|0");
}

// Verifies: ARC-020.
#[tokio::test]
async fn a_failed_statement_cannot_be_passed_over() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let result = ctx
        .transaction(CHANGE, async |tx| {
            tx.run::<AddItem>((id(1), "a", 1)).await?;
            let refused = tx.run::<AddItem>((id(2), "b", -1)).await;
            let name = "items_amount_not_below_zero".to_owned();
            assert_eq!(
                refused,
                Err(DbError::Refused {
                    kind: Constraint::Check,
                    name
                })
            );
            assert_eq!(
                tx.run::<AddItem>((id(3), "c", 1)).await,
                Err(DbError::Spoiled)
            );
            Ok::<_, DbError>("done")
        })
        .await;
    assert_eq!(result, Err(DbError::Spoiled));
    assert_eq!(everything(&database), "0|0|0");
}

// Verifies: ARC-020.
#[tokio::test]
async fn an_abandoned_statement_cannot_be_passed_over() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let result = ctx
        .transaction(CHANGE, async |tx| {
            tx.run::<AddItem>((id(1), "a", 1)).await?;
            let rest = tx.optional::<RestFor>((500,));
            assert!(
                tokio::time::timeout(Duration::from_millis(20), rest)
                    .await
                    .is_err()
            );
            Ok::<_, DbError>(())
        })
        .await;
    assert_eq!(result, Err(DbError::Spoiled));
    assert_eq!(amount(&mut ctx, id(1)).await, None);
}

// Verifies: ARC-020.
#[tokio::test]
async fn a_dropped_transaction_changes_nothing_and_frees_its_locks() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    add_items(&mut ctx, &[1]).await;
    let changed = Notify::new();
    let work = ctx.transaction(CHANGE, async |tx| {
        tx.run::<ChangeItem>((id(1), 5)).await?;
        changed.notify_one();
        pending::<()>().await;
        Ok::<_, DbError>(())
    });
    tokio::select! {
        _ = work => panic!("the work never ends by itself"),
        () = changed.notified() => {}
    }
    let again = ctx
        .transaction(CHANGE, async |tx| tx.run::<ChangeItem>((id(1), 7)).await)
        .await;
    assert_eq!(again, Ok::<_, DbError>(1));
    assert_eq!(amount(&mut ctx, id(1)).await, Some(1007));
}

// Verifies: ARC-020.
#[tokio::test]
async fn nothing_outlives_the_deadline() {
    let database = migrated().await;
    let kept = database.open("part_one");
    add_items(&mut context(&kept), &[1]).await;
    let mut hurried = Context::new(
        &kept,
        Deadline::after(Duration::from_millis(300)),
        request(),
    );
    let result = hurried
        .transaction(CHANGE, async |tx| {
            tx.run::<ChangeItem>((id(1), 5)).await?;
            tx.optional::<RestFor>((20_000,)).await
        })
        .await;
    assert_eq!(result, Err(DbError::TooLate));
    let late = hurried
        .transaction(CHANGE, async |_| Ok::<_, DbError>(()))
        .await;
    assert_eq!(late, Err(DbError::TooLate));

    let mut ctx = context(&kept);
    let again = ctx
        .transaction(CHANGE, async |tx| tx.run::<ChangeItem>((id(1), 7)).await)
        .await;
    assert_eq!(again, Ok::<_, DbError>(1));
    assert_eq!(amount(&mut ctx, id(1)).await, Some(1007));
}

// Verifies: ARC-020, ARC-023.
#[tokio::test]
async fn the_server_ends_long_statements_and_long_waits() {
    let database = migrated().await;
    let short = Duration::from_millis(100);
    let port = database.port();
    let slow = database.open_at(
        port,
        "part_one",
        Limits {
            statement: short,
            ..LIMITS
        },
    );
    let rest = async |tx: &mut Tx<'_>| tx.optional::<RestFor>((20_000,)).await;
    assert_eq!(
        context(&slow).transaction(CHANGE, rest).await,
        Err(DbError::TooLate)
    );

    let mut holder = database.context("part_one");
    add_items(&mut holder, &[1]).await;
    let impatient = database.open_at(
        port,
        "part_one",
        Limits {
            lock_wait: short,
            ..LIMITS
        },
    );
    let result = holder
        .transaction(CHANGE, async |tx| {
            tx.lock::<LockItems>(&[id(1)]).await?;
            let change = async |tx: &mut Tx<'_>| tx.run::<ChangeItem>((id(1), 1)).await;
            Ok::<_, DbError>(context(&impatient).transaction(CHANGE, change).await)
        })
        .await;
    assert_eq!(result, Ok(Err(DbError::Locked)));
}

// Verifies: ARC-020.
#[tokio::test]
async fn a_serialisation_error_is_repeated_three_times_at_most() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let attempts = AtomicU32::new(0);
    let fail = async |tx: &mut Tx<'_>, code: &str| {
        attempts.fetch_add(1, Ordering::Relaxed);
        tx.run::<AddItem>((id(1), "a", 1)).await?;
        tx.optional::<FailWith>((code,)).await
    };
    let result = ctx
        .transaction(CHANGE, async |tx| fail(tx, "40001").await)
        .await;
    assert_eq!(result, Err(DbError::Contention));
    assert_eq!(attempts.swap(0, Ordering::Relaxed), 4);

    let passed_over = ctx
        .transaction(CHANGE, async |tx| {
            let _ = fail(tx, "40001").await;
            Ok::<_, DbError>(())
        })
        .await;
    assert_eq!(passed_over, Err(DbError::Contention));
    assert_eq!(attempts.swap(0, Ordering::Relaxed), 4);

    let result = ctx
        .transaction(CHANGE, async |tx| fail(tx, "P0001").await)
        .await;
    assert_eq!(
        result,
        Err(DbError::Unexpected {
            code: "P0001".to_owned()
        })
    );
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    assert_eq!(everything(&database), "0|0|0");
}

/// Changes two items one after the other and meets the other writer in between once.
async fn change_both(
    ctx: &mut Context,
    order: [RowId; 2],
    meet: &Barrier,
    attempts: &AtomicU32,
) -> Result<u64, DbError> {
    let first_time = AtomicU32::new(1);
    let [first, second] = order;
    ctx.transaction(CHANGE, async |tx| {
        attempts.fetch_add(1, Ordering::Relaxed);
        tx.run::<ChangeItem>((first, 1)).await?;
        if first_time.swap(0, Ordering::Relaxed) == 1 {
            meet.wait().await;
        }
        tx.run::<ChangeItem>((second, 1)).await
    })
    .await
}

// Verifies: ARC-020, ARC-023.
#[tokio::test]
async fn after_a_deadlock_the_loser_is_done_again() {
    let database = migrated().await;
    let (mut one, mut two) = (database.context("part_one"), database.context("part_one"));
    add_items(&mut one, &[1, 2]).await;
    let (meet, attempts) = (Barrier::new(2), AtomicU32::new(0));
    let results = tokio::join!(
        change_both(&mut one, [id(1), id(2)], &meet, &attempts),
        change_both(&mut two, [id(2), id(1)], &meet, &attempts),
    );
    assert_eq!(results, (Ok(1), Ok(1)));
    assert_eq!(attempts.load(Ordering::Relaxed), 3);
    assert_eq!(amount(&mut one, id(1)).await, Some(1002));
    assert_eq!(amount(&mut one, id(2)).await, Some(1002));
}

/// Moves 1 from one item to the other 100 times and counts the attempts.
async fn move_often(ctx: &mut Context, from: RowId, to: RowId, attempts: &AtomicU32) {
    for _ in 0..100 {
        let result = ctx
            .transaction(CHANGE, async |tx| {
                attempts.fetch_add(1, Ordering::Relaxed);
                let locked = tx.lock::<LockItems>(&[from, to]).await?;
                assert!(locked.is_sorted() && locked.len() == 2);
                tx.run::<ChangeItem>((from, -1)).await?;
                tx.run::<ChangeItem>((to, 1)).await
            })
            .await;
        assert_eq!(result, Ok::<_, DbError>(1));
    }
}

// Verifies: ARC-023.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opposite_transfers_at_once_never_meet_in_a_deadlock() {
    let database = migrated().await;
    let (mut one, mut two) = (database.context("part_one"), database.context("part_one"));
    let (mut three, mut four) = (database.context("part_one"), database.context("part_one"));
    add_items(&mut one, &[1, 2]).await;
    let attempts = AtomicU32::new(0);
    tokio::join!(
        move_often(&mut one, id(1), id(2), &attempts),
        move_often(&mut two, id(2), id(1), &attempts),
        move_often(&mut three, id(1), id(2), &attempts),
        move_often(&mut four, id(2), id(1), &attempts),
    );
    assert_eq!(
        attempts.load(Ordering::Relaxed),
        400,
        "no attempt was repeated"
    );
    assert_eq!(amount(&mut one, id(1)).await, Some(1000));
    assert_eq!(amount(&mut one, id(2)).await, Some(1000));
}

// Verifies: ARC-023.
#[tokio::test]
async fn a_lock_outside_the_fixed_order_ends_the_transaction() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    add_items(&mut ctx, &[1, 2, 3]).await;
    let result = ctx
        .transaction(CHANGE, async |tx| {
            let first = tx.lock::<LockItems>(&[id(3), id(9), id(2)]).await?;
            assert_eq!(
                first,
                [(id(2), 1000), (id(3), 1000)],
                "existing rows in order"
            );
            assert_eq!(
                tx.lock::<LockItems>(&[id(1)]).await,
                Err(DbError::LockOrder)
            );
            tx.run::<ChangeItem>((id(2), 1))
                .await
                .or(Ok::<_, DbError>(0))
        })
        .await;
    assert_eq!(result, Err(DbError::Spoiled));
    assert_eq!(amount(&mut ctx, id(2)).await, Some(1000));
}

// Verifies: ARC-025.
#[tokio::test]
async fn a_change_is_seen_by_the_next_read_on_any_instance() {
    let database = migrated().await;
    let (mut writer, mut reader) = (
        database.context("part_one"),
        database.context("part_reader"),
    );
    add_items(&mut writer, &[1]).await;
    for step in 1..=20 {
        let change = async |tx: &mut Tx<'_>| tx.run::<ChangeItem>((id(1), 1)).await;
        assert_eq!(writer.transaction(CHANGE, change).await, Ok(1));
        assert_eq!(amount(&mut reader, id(1)).await, Some(1000 + step));
    }
}

// Verifies: ARC-027.
#[tokio::test]
async fn results_are_the_same_without_kept_connections_and_statements() {
    let database = migrated().await;
    let kept = database.open("part_one");
    add_items(&mut context(&kept), &[1, 2]).await;
    for step in 1..=5 {
        let change = async |tx: &mut Tx<'_>, key: RowId| tx.run::<ChangeItem>((key, 3)).await;
        let warm = context(&kept)
            .transaction(CHANGE, async |tx| change(tx, id(1)).await)
            .await;
        let mut cold = database.context("part_one");
        assert_eq!(
            warm,
            cold.transaction(CHANGE, async |tx| change(tx, id(2)).await)
                .await
        );
        assert_eq!(
            amount(&mut context(&kept), id(1)).await,
            Some(1000 + 3 * step)
        );
        assert_eq!(
            amount(&mut database.context("part_one"), id(2)).await,
            Some(1000 + 3 * step)
        );
    }
}

// Verifies: ARC-028.
#[tokio::test]
async fn history_can_only_grow_for_every_role() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    add_items(&mut ctx, &[1]).await;
    let add = async |tx: &mut Tx<'_>| tx.run::<AddMove>((id(5), id(1), 1)).await;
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

// Verifies: ARC-020.
#[tokio::test]
async fn an_error_never_repeats_a_value_of_a_row() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let result = ctx
        .transaction(CHANGE, async |tx| {
            tx.run::<AddItem>((id(1), "Ada Lovelace", 1)).await?;
            tx.run::<AddItem>((id(2), "Ada Lovelace", 1)).await
        })
        .await;
    let error = result.unwrap_err();
    let name = "items_label_once".to_owned();
    assert_eq!(
        error,
        DbError::Refused {
            kind: Constraint::Unique,
            name
        }
    );
    assert!(!format!("{error} {error:?}").contains("Ada"));
}

// Verifies: ARC-020, ARC-024.
#[tokio::test]
async fn boxed_work_can_borrow_and_still_move_between_threads() {
    fn can_move<T: Send>(value: T) -> T {
        value
    }
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let (label, attempts) = (String::from("a"), AtomicU32::new(0));
    let work = ctx.transaction_boxed(CHANGE, |tx| {
        Box::pin(async {
            tx.run::<AddItem>((id(1), &label, 1)).await?;
            if attempts.fetch_add(1, Ordering::Relaxed) == 0 {
                tx.optional::<FailWith>(("40001",)).await?;
            }
            tx.lock::<LockItems>(&[id(1)]).await
        })
    });
    assert_eq!(can_move(work).await, Ok::<_, DbError>(vec![(id(1), 1)]));
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    let read = ctx.read_boxed(|rx| Box::pin(async { rx.optional::<FindItem>((id(1),)).await }));
    let found = can_move(read).await;
    assert_eq!(
        Result::<_, DbError>::unwrap(found).map(|row| row.0),
        Some(label)
    );
}
