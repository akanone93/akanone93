// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits along the life of a movement, also of many at the same moment.

use pricing_limits::{
    Limit, LimitRequest, LimitRules, Measure, Period, PricingError, Reached, Reserved, Scope, Side,
    Verdict,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

use crate::harness::{TestDb, migrated};
use crate::support::{at, code, empty_place, limit, movement, rules, units};
use crate::work::{NOON, Step, check, movement_id, reserve, settle};

fn send(amount: i64, time: &str) -> LimitRequest {
    movement("p2p_transfer", units("XOF", amount), time)
}

fn reached(answer: Reserved) -> Reached {
    match answer {
        Reserved::No(Verdict {
            refusal: Some(refusal),
            ..
        }) => refusal.reached,
        other => panic!("not refused: {other:?}"),
    }
}

/// Reserves movements side by side, each on a connection of its own, and returns the answers.
async fn at_once(db: &TestDb<'_>, rules: &LimitRules, movements: &[LimitRequest]) -> Vec<Reserved> {
    let mut running = tokio::task::JoinSet::new();
    let database = db.open("part_core");
    for (place, request) in movements.iter().enumerate() {
        let mut context = crate::harness::context(&database);
        let (rules, request) = (rules.clone(), request.clone());
        let id = movement_id(u8::try_from(place + 1).unwrap());
        running.spawn(async move {
            (
                place,
                reserve(&mut context, &rules, &request, id, Some(units("XOF", 0)))
                    .await
                    .unwrap(),
            )
        });
    }
    let mut answers = running.join_all().await;
    answers.sort_by_key(|(place, _)| *place);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

// XT-15.
// Verifies: PRL-033.
// Example: PRL-033/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_ten_transfers_at_the_same_moment_two_fit() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 5_000)], empty_place());
    let first = movement_id(100);
    let used = reserve(&mut context, &rules, &send(4_000, NOON), first, None).await;
    assert_eq!(used, Ok(Reserved::Yes));
    settle(&mut context, first, Step::Confirm).await.unwrap();
    let answers = at_once(&db, &rules, &vec![send(400, NOON); 10]).await;
    let (accepted, refused): (Vec<_>, Vec<_>) = answers
        .into_iter()
        .partition(|answer| *answer == Reserved::Yes);
    assert_eq!((accepted.len(), refused.len()), (2, 8));
    let resets_at = at("2027-01-10T18:15:00.000Z");
    for answer in refused {
        let expected = Reached::Amount {
            remaining: units("XOF", 200),
            resets_at,
        };
        assert_eq!(reached(answer), expected);
    }
    assert_eq!(
        db.ask("SELECT used, reserved FROM pricing.counters WHERE used > 0"),
        "4000|800"
    );
}

// Verifies: PRL-033.
#[test]
fn movements_at_the_same_moment_never_exceed_a_limit_together() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut runner = TestRunner::new(Config {
        cases: 12,
        ..Config::default()
    });
    let amounts = proptest::collection::vec((1..500_i64, 0..3_usize), 2..10);
    let maximums = (100..1_500_i64, 100..1_500_i64, 1..8_i64);
    runner
        .run(&(amounts, maximums), |(movements, (day, wallet, count))| {
            runtime.block_on(async {
                let db = migrated().await;
                let on_wallet = Limit { scope: Scope::Wallet, ..limit("wallet", Period::Rolling24h, wallet) };
                let counted = Limit { measure: Measure::Count, currency: None, ..limit("count", Period::Month, count) };
                let receiver = Limit {
                    side: Side::Receiver, scope: Scope::Wallet, measure: Measure::Balance,
                    ..limit("balance", Period::Always, 700)
                };
                let rules = rules(vec![limit("day", Period::Day, day), on_wallet, counted, receiver], empty_place());
                let requests: Vec<LimitRequest> = movements.iter().map(|(amount, receiver)| {
                    let mut request = send(*amount, NOON);
                    let side = request.receiver.as_mut().unwrap();
                    side.keys.insert(Scope::Wallet, code(&format!("wallet_{receiver}")));
                    request
                }).collect();
                let answers = at_once(&db, &rules, &requests).await;
                let accepted: Vec<&(i64, usize)> = movements.iter().zip(&answers)
                    .filter(|(_, answer)| **answer == Reserved::Yes).map(|(movement, _)| movement).collect();
                let sum: i64 = accepted.iter().map(|(amount, _)| amount).sum();
                prop_assert!(sum <= day.min(wallet));
                prop_assert!(i64::try_from(accepted.len()).unwrap() <= count);
                for place in 0..3 {
                    let received: i64 = accepted.iter().filter(|(_, to)| *to == place).map(|(amount, _)| amount).sum();
                    prop_assert!(received <= 700);
                }
                let of = |limit: &str| db.ask(&format!("SELECT coalesce(sum(reserved), 0) FROM pricing.counters WHERE limit_code = '{limit}'"));
                prop_assert_eq!(of("day"), sum.to_string());
                prop_assert_eq!(of("count"), accepted.len().to_string());
                Ok(())
            })
        })
        .unwrap();
}

// Verifies: PRL-032.
#[tokio::test]
async fn what_is_reserved_is_used_or_free_again() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 1_000)], empty_place());
    let counter = || db.ask("SELECT used, reserved FROM pricing.counters");
    let (one, two) = (movement_id(1), movement_id(2));
    assert_eq!(
        reserve(&mut context, &rules, &send(600, NOON), one, None).await,
        Ok(Reserved::Yes)
    );
    assert_eq!(counter(), "0|600");
    let refused = reserve(&mut context, &rules, &send(600, NOON), two, None)
        .await
        .unwrap();
    assert!(matches!(reached(refused), Reached::Amount { .. }));
    settle(&mut context, one, Step::Release).await.unwrap();
    assert_eq!(counter(), "0|0");
    assert_eq!(
        reserve(&mut context, &rules, &send(600, NOON), two, None).await,
        Ok(Reserved::Yes)
    );
    settle(&mut context, two, Step::Confirm).await.unwrap();
    assert_eq!(counter(), "600|0");
    settle(&mut context, two, Step::Confirm)
        .await
        .expect("a repeat changes nothing");
    assert_eq!(counter(), "600|0");
    let wrong = [
        (one, Step::Confirm, PricingError::ChangedMeanwhile),
        (two, Step::Release, PricingError::ChangedMeanwhile),
        (movement_id(3), Step::Confirm, PricingError::NotFound),
    ];
    for (movement, step, error) in wrong {
        assert_eq!(settle(&mut context, movement, step).await, Err(error));
    }
    assert_eq!(counter(), "600|0");
}

// Verifies: PRL-032.
#[tokio::test]
async fn a_repeat_gets_the_same_answer_and_takes_nothing() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 1_000)], empty_place());
    let id = movement_id(1);
    for _ in 0..3 {
        let answer = reserve(&mut context, &rules, &send(700, NOON), id, None).await;
        assert_eq!(answer, Ok(Reserved::Yes));
    }
    assert_eq!(db.ask("SELECT reserved FROM pricing.counters"), "700");
    let other = reserve(&mut context, &rules, &send(701, NOON), id, None).await;
    assert_eq!(other, Err(PricingError::ChangedMeanwhile));
}

// Verifies: PRL-036.
#[tokio::test]
async fn a_returned_movement_frees_its_counter_unless_the_limit_says_otherwise() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let kept = Limit {
        frees_on_return: false,
        ..limit("kept", Period::Day, 1_000)
    };
    let rules = rules(
        vec![limit("freed", Period::Day, 1_000), kept],
        empty_place(),
    );
    let id = movement_id(1);
    assert_eq!(
        reserve(&mut context, &rules, &send(700, NOON), id, None).await,
        Ok(Reserved::Yes)
    );
    let early = settle(&mut context, id, Step::Return).await;
    assert_eq!(early, Err(PricingError::ChangedMeanwhile));
    settle(&mut context, id, Step::Confirm).await.unwrap();
    settle(&mut context, id, Step::Return).await.unwrap();
    settle(&mut context, id, Step::Return).await.unwrap();
    let used = db.ask("SELECT limit_code, used FROM pricing.counters ORDER BY limit_code");
    assert_eq!(used, "freed|0\nkept|700");
}

// Verifies: PRL-036.
#[tokio::test]
async fn a_rolling_period_forgets_what_is_old() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(
        vec![limit("rolling", Period::Rolling24h, 1_000)],
        empty_place(),
    );
    let mut take = async |number, amount, time| {
        let id = movement_id(number);
        let answer = reserve(&mut context, &rules, &send(amount, time), id, None)
            .await
            .unwrap();
        if answer == Reserved::Yes {
            settle(&mut context, id, Step::Confirm).await.unwrap();
            return None;
        }
        Some(reached(answer))
    };
    assert_eq!(take(1, 600, "2027-01-10T08:00:00.000Z").await, None);
    assert_eq!(take(2, 400, "2027-01-10T20:00:00.000Z").await, None);
    let resets_at = at("2027-01-11T08:00:00.000Z");
    let refused = Reached::Amount {
        remaining: units("XOF", 0),
        resets_at,
    };
    assert_eq!(take(3, 1, "2027-01-11T07:59:59.999Z").await, Some(refused));
    assert_eq!(take(4, 600, "2027-01-11T08:00:00.000Z").await, None);
    settle(&mut context, movement_id(1), Step::Return)
        .await
        .unwrap();
    assert_eq!(
        db.ask("SELECT used FROM pricing.counters"),
        "1000",
        "the first is over already"
    );
}

// Verifies: PRL-034.
#[tokio::test]
async fn the_balance_of_the_receiver_counts_with_what_is_on_its_way() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let balance = Limit {
        measure: Measure::Balance,
        scope: Scope::Wallet,
        side: Side::Receiver,
        ..limit("balance", Period::Always, 1_000)
    };
    let rules = rules(vec![balance], empty_place());
    let holds = |units_of| Some(units("XOF", units_of));
    let missing = reserve(&mut context, &rules, &send(1, NOON), movement_id(1), None).await;
    assert_eq!(
        missing,
        Err(PricingError::Request {
            field: "receiver_balance"
        })
    );
    let first = reserve(
        &mut context,
        &rules,
        &send(300, NOON),
        movement_id(1),
        holds(500),
    )
    .await;
    assert_eq!(first, Ok(Reserved::Yes));
    let second = reserve(
        &mut context,
        &rules,
        &send(201, NOON),
        movement_id(2),
        holds(500),
    )
    .await;
    assert_eq!(reached(second.unwrap()), Reached::Receiver);
    settle(&mut context, movement_id(1), Step::Confirm)
        .await
        .unwrap();
    let third = reserve(
        &mut context,
        &rules,
        &send(200, NOON),
        movement_id(2),
        holds(800),
    )
    .await;
    assert_eq!(third, Ok(Reserved::Yes));
}

// Verifies: PRL-030.
#[tokio::test]
async fn a_check_reserves_nothing_and_says_the_same_as_the_reservation() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let receivers = Limit {
        measure: Measure::Receivers,
        currency: None,
        ..limit("receivers", Period::Day, 1)
    };
    let rules = rules(vec![receivers], empty_place());
    let mut to_other = send(5, NOON);
    to_other.counterparty = Some(code("other"));
    assert_eq!(
        check(&mut context, &rules, &send(5, NOON), None).await,
        Verdict::default()
    );
    assert_eq!(db.ask("SELECT count(*) FROM pricing.counters"), "0");
    for number in [1, 2] {
        let again = reserve(
            &mut context,
            &rules,
            &send(5, NOON),
            movement_id(number),
            None,
        )
        .await;
        assert_eq!(again, Ok(Reserved::Yes), "the receiver is known");
    }
    let said = check(&mut context, &rules, &to_other, None).await;
    let refused = reserve(&mut context, &rules, &to_other, movement_id(3), None)
        .await
        .unwrap();
    assert_eq!(refused, Reserved::No(said));
    assert!(matches!(
        reached(refused),
        Reached::Count { allowed: 1, .. }
    ));
}
