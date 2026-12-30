// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One idempotency key has one effect and one answer, whatever happens in between.

use std::collections::BTreeMap;
use std::time::Duration;

use kit_db::{
    Cause, Context, Database, DbError, IdempotencyKey, Intention, Limits, Once, Refusal, RowId,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use crate::faults::cut_at_completion;
use crate::harness::{LIMITS, TestDb, context_for, id, migrated};
use crate::modules::Sample;
use crate::sample::{AddItem, FindItem};

const TRANSFER: Cause = Cause::operation("sample.Transfer");

/// The refusals of the sample operation.
#[derive(Debug, Clone, PartialEq)]
enum Refused {
    /// Final for the intention.
    TooMuch,
    /// The same request may succeed later.
    Busy,
    Database(DbError),
}

impl From<DbError> for Refused {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl Refusal for Refused {
    fn keep(&self) -> Option<Vec<u8>> {
        matches!(self, Self::TooMuch).then(|| b"too_much".to_vec())
    }

    fn read(kept: &[u8]) -> Option<Self> {
        (kept == b"too_much").then_some(Self::TooMuch)
    }
}

fn key(number: u8) -> IdempotencyKey {
    IdempotencyKey::parse(&format!("0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a{number:02x}")).unwrap()
}

/// Adds an item and then gives this answer. A second effect would stand as a second item.
async fn transfer(
    ctx: &mut Context,
    number: u8,
    item: u8,
    result: Result<(), Refused>,
) -> Result<Once<RowId>, Refused> {
    ctx.once(Intention::new(Sample, key(number)), TRANSFER, async |tx| {
        tx.run::<AddItem>((id(item), &format!("item {item}"), 100))
            .await?;
        result.clone().map(|()| id(item))
    })
    .await
}

fn effects(database: &TestDb<'_>) -> String {
    database.ask(
        "SELECT (SELECT count(*) FROM sample.items), (SELECT count(*) FROM sample.kit_requests),
            (SELECT count(*) FROM kit.causes WHERE op = 'sample.Transfer')",
    )
}

// Verifies: ARC-055, ARC-030.
#[tokio::test]
async fn a_repeat_gets_the_first_answer_and_has_no_effect() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut ctx = context_for(&kept, "pty_a", 1);
    assert_eq!(
        transfer(&mut ctx, 1, 1, Ok(())).await,
        Ok(Once::First(id(1)))
    );
    for item in 2..5 {
        let again = transfer(&mut ctx, 1, item, Err(Refused::Busy)).await;
        assert_eq!(again, Ok(Once::Repeat(id(1))));
    }
    assert_eq!(effects(&database), "1|1|1");
}

// Verifies: ARC-055.
// Example: ARC-055/a.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_requests_at_the_same_moment_on_two_instances_have_one_effect() {
    let database = migrated().await;
    let instances = [database.open("part_one"), database.open("part_one")];
    for round in 1..=30 {
        let mut one = context_for(&instances[0], "pty_a", 1);
        let mut two = context_for(&instances[1], "pty_a", 1);
        let (one, two) = tokio::join!(
            transfer(&mut one, round, round, Ok(())),
            transfer(&mut two, round, round + 100, Ok(())),
        );
        let (one, two) = (one.unwrap(), two.unwrap());
        assert_ne!(
            matches!(one, Once::First(_)),
            matches!(two, Once::First(_)),
            "exactly one is the first"
        );
        assert_eq!(one.answer(), two.answer());
        assert_eq!(effects(&database), format!("{round}|{round}|{round}"));
    }
}

// Verifies: ARC-055.
// Example: ARC-055/b.
#[tokio::test]
async fn a_key_with_other_content_is_refused() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let first = transfer(&mut context_for(&kept, "pty_a", 1), 1, 1, Ok(())).await;
    assert_eq!(first, Ok(Once::First(id(1))));
    let other = transfer(&mut context_for(&kept, "pty_a", 2), 1, 2, Ok(())).await;
    assert_eq!(other, Err(DbError::KeyReused.into()));
    let code = kit_errors::Failure::from(DbError::KeyReused.general().unwrap()).code();
    assert_eq!(code.to_string(), "WLT-0007");
    assert_eq!(effects(&database), "1|1|1");
}

// Verifies: ARC-055.
#[tokio::test]
async fn a_key_counts_for_one_principal_and_one_operation() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut own = context_for(&kept, "pty_a", 1);
    let mut foreign = context_for(&kept, "pty_b", 2);
    assert_eq!(
        transfer(&mut own, 1, 1, Ok(())).await,
        Ok(Once::First(id(1)))
    );
    let second = transfer(&mut foreign, 1, 2, Ok(())).await;
    assert_eq!(second, Ok(Once::First(id(2))), "another principal");
    let intention = Intention::new(Sample, key(1));
    let other = Cause::operation("sample.Close");
    let third = own.once(intention, other, async |_| Ok::<_, DbError>(id(3)));
    assert_eq!(third.await, Ok(Once::First(id(3))), "another operation");
}

// Verifies: ARC-055.
#[tokio::test]
async fn a_final_refusal_is_the_answer_and_takes_the_work_back() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut ctx = context_for(&kept, "pty_a", 1);
    let refused = transfer(&mut ctx, 1, 1, Err(Refused::TooMuch)).await;
    assert_eq!(refused, Err(Refused::TooMuch));
    assert_eq!(
        effects(&database),
        "0|1|1",
        "the item is gone, the answer stands"
    );
    let again = transfer(&mut ctx, 1, 1, Ok(())).await;
    assert_eq!(again, Err(Refused::TooMuch), "a late copy cannot succeed");

    let busy = transfer(&mut ctx, 2, 2, Err(Refused::Busy)).await;
    assert_eq!(busy, Err(Refused::Busy));
    assert_eq!(effects(&database), "0|1|1", "nothing is kept");
    assert_eq!(
        transfer(&mut ctx, 2, 2, Ok(())).await,
        Ok(Once::First(id(2)))
    );
}

/// The first request holds its transaction open until it is told to go on.
async fn slow(ctx: &mut Context, begun: &Notify, go_on: &Notify) -> Result<Once<RowId>, DbError> {
    ctx.once(Intention::new(Sample, key(1)), TRANSFER, async |tx| {
        tx.run::<AddItem>((id(1), "slow", 100)).await?;
        begun.notify_one();
        go_on.notified().await;
        Ok(id(1))
    })
    .await
}

// Verifies: ARC-055.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_repeat_waits_for_the_running_request_without_keeping_a_connection() {
    let database = migrated().await;
    let first = database.open("part_one");
    let single = Limits {
        connections: 1,
        ..LIMITS
    };
    let second = database.open_at(database.port(), "part_one", single);
    let (begun, go_on) = (Notify::new(), Notify::new());
    let mut ctx = context_for(&first, "pty_a", 1);
    let repeats = async {
        begun.notified().await;
        let mut ctx = context_for(&second, "pty_a", 1);
        transfer(&mut ctx, 1, 2, Ok(())).await
    };
    let others = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        for _ in 0..5 {
            let mut ctx = context_for(&second, "pty_b", 1);
            let found = ctx.read(async |rx| rx.optional::<FindItem>((id(9),)).await);
            assert_eq!(found.await, Ok::<_, DbError>(None));
        }
        go_on.notify_one();
    };
    let (one, two, ()) = tokio::join!(slow(&mut ctx, &begun, &go_on), repeats, others);
    assert_eq!(one, Ok(Once::First(id(1))));
    assert_eq!(two, Ok(Once::Repeat(id(1))));
}

// Verifies: ARC-055.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_repeat_that_waits_too_long_learns_that_the_request_still_runs() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (begun, go_on) = (Notify::new(), Notify::new());
    let mut ctx = context_for(&kept, "pty_a", 1);
    let repeat = async {
        begun.notified().await;
        let mut ctx = context_for(&kept, "pty_a", 1);
        let result = transfer(&mut ctx, 1, 2, Ok(())).await;
        go_on.notify_one();
        result
    };
    let (one, two) = tokio::join!(slow(&mut ctx, &begun, &go_on), repeat);
    assert_eq!(two, Err(DbError::StillRunning.into()));
    let code = kit_errors::Failure::from(DbError::StillRunning.general().unwrap()).code();
    assert_eq!(code.to_string(), "WLT-0008");
    assert_eq!(one, Ok(Once::First(id(1))));
}

// Verifies: ARC-055.
#[tokio::test]
async fn a_repeat_after_a_lost_completion_finds_what_stands() {
    for reaches_server in [true, false] {
        let database = migrated().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let through = listener.local_addr().unwrap().port();
        let broken = database.open_at(through, "part_one", LIMITS);
        let mut ctx = context_for(&broken, "pty_a", 1);
        let (lost, ()) = tokio::join!(
            transfer(&mut ctx, 1, 1, Ok(())),
            cut_at_completion(listener, database.port(), reaches_server),
        );
        let unknown = DbError::OutcomeUnknown { cause: id(0) }.general();
        assert_eq!(unknown, None, "an unknown outcome is no refusal");
        assert!(
            matches!(lost, Err(Refused::Database(DbError::OutcomeUnknown { .. }))),
            "{lost:?}"
        );
        let kept = database.open("part_one");
        let again = transfer(&mut context_for(&kept, "pty_a", 1), 1, 2, Ok(())).await;
        let expected = if reaches_server {
            Once::Repeat(id(1))
        } else {
            Once::First(id(2))
        };
        assert_eq!(again, Ok(expected));
        assert_eq!(effects(&database), "1|1|1");
    }
}

// Verifies: ARC-055.
#[tokio::test]
async fn the_database_keeps_an_answer_until_its_time_is_over() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    assert!(transfer(&mut ctx, 1, 1, Ok(())).await.is_ok());
    let for_ever = Intention::new(Sample, key(2)).kept_for_ever();
    let movement = ctx.once(for_ever, TRANSFER, async |_| Ok::<_, DbError>(id(2)));
    assert_eq!(movement.await, Ok(Once::First(id(2))));
    let copy = "INSERT INTO sample.kit_requests (key, principal, op, content)
        SELECT key, principal, op, content FROM sample.kit_requests";
    for (statement, code) in [
        ("UPDATE sample.kit_requests SET answer = 'x'", "WC003"),
        ("UPDATE sample.kit_requests SET kept_until = now()", "WC003"),
        ("DELETE FROM sample.kit_requests", "WC003"),
        (copy, "23505"),
    ] {
        let answer = database.as_module(&[statement]).unwrap_err();
        assert!(answer.contains(code), "{statement}: {answer}");
    }

    let past = "INSERT INTO sample.kit_requests (key, principal, op, content, first_at, kept_until)
        SELECT uuidv7(), 'pty_a', 'sample.Old', sha256('a'), now() - interval '8 days',
            now() - interval '1 s' FROM generate_series(1, 3)";
    database.as_module(&[past]).unwrap();
    assert_eq!(ctx.forget_requests(Sample).await, Ok(3));
    assert_eq!(ctx.forget_requests(Sample).await, Ok(0));
    assert_eq!(
        database.ask("SELECT count(*) FROM sample.kit_requests"),
        "2"
    );
}

/// Two requests that arrive together, each with a principal, a key and a content.
type Pair = [(u8, u8, u8); 2];

async fn play(database: &TestDb<'_>, instances: &[Database; 2], pairs: &[(Pair, bool)]) {
    let mut answers: BTreeMap<(u8, u8), (u8, Option<RowId>)> = BTreeMap::new();
    for (place, (pair, refused)) in (0_u8..).zip(pairs) {
        let ask = async |instance: &Database, request: (u8, u8, u8), item: u8| {
            let (principal, number, content) = request;
            let mut ctx = context_for(instance, &format!("pty_{principal}"), content);
            let result = if *refused {
                Err(Refused::TooMuch)
            } else {
                Ok(())
            };
            transfer(&mut ctx, number, item, result).await
        };
        let [first, second] = instances;
        let [left, right] = *pair;
        let (one, two) = tokio::join!(
            ask(first, left, place),
            ask(second, right, place.saturating_add(100)),
        );
        for ((principal, number, content), result) in pair.iter().zip([one, two]) {
            let answer = match result {
                Ok(answer) => Some(answer.answer()),
                Err(Refused::TooMuch) => None,
                Err(Refused::Database(DbError::KeyReused)) => {
                    let known = answers.get(&(*principal, *number));
                    // The other one of the pair may have been faster.
                    assert!(known.is_none_or(|(first, _)| first != content));
                    continue;
                }
                Err(other) => panic!("unexpected: {other:?}"),
            };
            let known = answers
                .entry((*principal, *number))
                .or_insert((*content, answer));
            assert_eq!(*known, (*content, answer), "one key has one answer");
        }
    }
    let done = answers.values().filter(|(_, answer)| answer.is_some());
    let items = database.ask("SELECT count(*) FROM sample.items");
    assert_eq!(items, done.count().to_string());
}

// Verifies: ARC-055.
#[test]
fn any_order_of_requests_on_two_instances_gives_one_effect_for_each_key() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let config = Config {
        cases: 24,
        failure_persistence: None,
        ..Config::default()
    };
    let mut runner =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let request = (0_u8..2, 0_u8..3, 0_u8..2);
    let pair = prop_oneof![
        request.clone().prop_map(|same| [same, same]),
        [request.clone(), request],
    ];
    let pairs = prop::collection::vec((pair, any::<bool>()), 1..12);
    let result = runner.run(&pairs, |pairs| {
        runtime.block_on(async {
            let database = migrated().await;
            let instances = [database.open("part_one"), database.open("part_one")];
            play(&database, &instances, &pairs).await;
        });
        Ok(())
    });
    result.unwrap();
}

// Verifies: ARC-055, ARC-030.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn boxed_work_borrows_from_outside_and_moves_between_threads() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let submit = async move |label: String| {
        let mut ctx = context_for(&kept, "pty_a", 1);
        let intention = Intention::new(Sample, key(1)).kept_for_ever();
        let label = label.as_str();
        ctx.once_boxed(intention, TRANSFER, |tx| {
            Box::pin(async move {
                tx.run::<AddItem>((id(1), label, 1)).await?;
                Ok::<_, DbError>(id(1))
            })
        })
        .await
    };
    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(async move { submit("borrowed".to_owned()).await });
    assert_eq!(
        tasks.join_next().await.unwrap().unwrap(),
        Ok(Once::First(id(1)))
    );
}
