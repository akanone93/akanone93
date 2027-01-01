// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Connections that break at every point of a transaction.

use std::fmt::Write;
use std::time::Duration;

use kit_db::{Cause, Context, DbError, RowId, Tx};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::harness::{LIMITS, TestDb, context, id, migrated};
use crate::sample::tools::{OwnProcess, RestFor};
use crate::sample::{AddEvent, AddItem, AddMove, ChangeItem};

const COMPLETE: Cause = Cause::operation("sample.Complete");

/// What stands of the movement: item, line of history, event, cause.
fn traces(database: &TestDb<'_>) -> String {
    database.ask(
        "SELECT (SELECT count(*) FROM sample.items), (SELECT count(*) FROM sample.moves),
            (SELECT count(*) FROM sample.events),
            (SELECT count(*) FROM kit.causes WHERE op = 'sample.Complete')",
    )
}

/// State, history and event of one movement; the connection is killed after this many steps.
async fn complete(
    ctx: &mut Context,
    database: &TestDb<'_>,
    killed_after: Option<usize>,
) -> Result<u64, DbError> {
    ctx.transaction(COMPLETE, async |tx| {
        let process = tx.optional::<OwnProcess>(()).await?.unwrap().0;
        for step in 0..=3 {
            if killed_after == Some(step) {
                database.ask(&format!("SELECT pg_terminate_backend({process}, 5000)"));
            }
            match step {
                0 => tx.run::<AddItem>((id(1), "a", 1)).await?,
                1 => tx.run::<AddMove>((id(2), id(1), 1)).await?,
                2 => tx.run::<AddEvent>((id(3), id(1))).await?,
                _ => 0,
            };
        }
        Ok(3)
    })
    .await
}

// Verifies: ARC-020.
// Example: ARC-020/a.
#[tokio::test]
async fn a_kill_between_any_two_steps_leaves_all_or_nothing() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut ctx = context(&kept);
    for step in 0..=2 {
        let result = complete(&mut ctx, &database, Some(step)).await;
        assert_eq!(result, Err(DbError::Unavailable), "step {step}");
        assert_eq!(traces(&database), "0|0|0|0", "step {step}");
    }
    let last = complete(&mut ctx, &database, Some(3)).await;
    assert!(
        matches!(last, Err(DbError::OutcomeUnknown { .. })),
        "{last:?}"
    );
    assert_eq!(traces(&database), "0|0|0|0");
    assert_eq!(complete(&mut ctx, &database, None).await, Ok(3));
    assert_eq!(traces(&database), "1|1|1|1");
}

// Verifies: ARC-020.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_within_a_statement_leaves_nothing_and_the_next_work_succeeds() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let (tell, mut told) = tokio::sync::mpsc::channel(1);
    let work = ctx.transaction(COMPLETE, async |tx| {
        tx.run::<AddItem>((id(1), "a", 1)).await?;
        tell.send(tx.optional::<OwnProcess>(()).await?.unwrap().0)
            .await
            .unwrap();
        tx.optional::<RestFor>((20_000,)).await
    });
    let kill = async {
        let process = told.recv().await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        database.ask(&format!("SELECT pg_terminate_backend({process}, 5000)"))
    };
    let (result, killed) = tokio::join!(work, kill);
    assert_eq!((result, killed.as_str()), (Err(DbError::Unavailable), "t"));
    assert_eq!(traces(&database), "0|0|0|0");
    assert_eq!(complete(&mut ctx, &database, None).await, Ok(3));
}

/// Passes one connection on until the client completes a transaction, then cuts it. The
/// completion itself reaches the server only when asked for.
pub(crate) async fn cut_at_completion(listener: TcpListener, server: u16, reaches_server: bool) {
    let (mut client, _) = listener.accept().await.unwrap();
    let mut server = TcpStream::connect(("127.0.0.1", server)).await.unwrap();
    loop {
        let (mut asked, mut answered) = (Vec::with_capacity(65_536), Vec::with_capacity(65_536));
        tokio::select! {
            read = client.read_buf(&mut asked) => {
                assert!(read.unwrap() > 0, "the client left before the completion");
                let completes = asked.windows(7).any(|part| part == b"COMMIT\0");
                if completes && !reaches_server {
                    return;
                }
                server.write_all(&asked).await.unwrap();
                if completes {
                    assert!(server.read_buf(&mut answered).await.unwrap() > 0);
                    return;
                }
            }
            read = server.read_buf(&mut answered) => {
                assert!(read.unwrap() > 0, "the server left before the completion");
                client.write_all(&answered).await.unwrap();
            }
        }
    }
}

fn exists(database: &TestDb<'_>, cause: RowId) -> bool {
    let mut hex = String::new();
    for byte in cause.as_bytes() {
        write!(hex, "{byte:02x}").unwrap();
    }
    database.ask(&format!(
        "SELECT count(*) FROM kit.causes WHERE id = '{hex}'"
    )) == "1"
}

// Verifies: ARC-020.
#[tokio::test]
async fn a_connection_lost_at_the_completion_leaves_the_outcome_open() {
    for reaches_server in [true, false] {
        let database = migrated().await;
        add_item(&mut database.context("part_one")).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let through = database.open_at(port, "part_one", LIMITS);
        let mut ctx = context(&through);
        let change = async |tx: &mut Tx<'_>| tx.run::<ChangeItem>((id(1), 1)).await;
        let (result, ()) = tokio::join!(
            ctx.transaction(COMPLETE, change),
            cut_at_completion(listener, database.port(), reaches_server),
        );
        let Err(DbError::OutcomeUnknown { cause }) = result else {
            panic!("the outcome is not known, but the answer was {result:?}");
        };
        assert_eq!(exists(&database, cause), reaches_server);
        let expected = if reaches_server { "2" } else { "1" };
        assert_eq!(database.ask("SELECT amount FROM sample.items"), expected);
    }
}

async fn add_item(ctx: &mut Context) {
    let add = async |tx: &mut Tx<'_>| tx.run::<AddItem>((id(1), "a", 1)).await;
    assert_eq!(
        ctx.transaction(Cause::operation("sample.Add"), add).await,
        Ok(1)
    );
}

/// Passes every connection on for as long as it is asked.
async fn pass_on(listener: TcpListener, server: u16) {
    let mut open = tokio::task::JoinSet::new();
    loop {
        let (mut client, _) = listener.accept().await.unwrap();
        open.spawn(async move {
            let mut server = TcpStream::connect(("127.0.0.1", server)).await.unwrap();
            // Whoever leaves first ends both; that is no finding here.
            let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
        });
    }
}

// Verifies: ARC-014 (F). Fault: F-12. The databases of one institution refuse every connection:
// its work ends as surely not done, the other institution notices nothing, and the first goes on
// by itself once its database is back. The latency under load is measured on the reference
// installation, not here.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refused_connections_of_one_institution_leave_the_other_alone() {
    let (ours, theirs) = (migrated().await, migrated().await);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let (refused, kept) = (
        ours.open_at(port, "part_one", LIMITS),
        theirs.open("part_one"),
    );
    let (mut down, mut up) = (context(&refused), context(&kept));
    let failing = async {
        for _ in 0..20 {
            let done = complete(&mut down, &ours, None).await;
            assert_eq!(done, Err(DbError::Unavailable));
        }
    };
    let working = async {
        add_item(&mut up).await;
        for _ in 0..50 {
            let change = async |tx: &mut Tx<'_>| tx.run::<ChangeItem>((id(1), 1)).await;
            assert_eq!(up.transaction(COMPLETE, change).await, Ok(1));
        }
    };
    tokio::join!(failing, working);
    assert_eq!(theirs.ask("SELECT amount FROM sample.items"), "51");
    assert_eq!(traces(&ours), "0|0|0|0");
    let back = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    tokio::select! {
        () = pass_on(back, ours.port()) => unreachable!(),
        done = complete(&mut down, &ours, None) => assert_eq!(done, Ok(3)),
    }
    assert_eq!(traces(&ours), "1|1|1|1");
}
