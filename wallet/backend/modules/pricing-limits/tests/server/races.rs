// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Two people paying each other at once, and a stop between reserving and completing.

use std::collections::BTreeMap;

use kit_db::{Cause, DbError, Tx};
use pricing_limits::{
    Limit, LimitRequest, LimitRules, Period, PricingError, ReferenceRates, Reserved, Scope, Side,
};

use crate::harness::{TestDb, context, migrated};
use crate::support::{code, empty_place, limit, movement, rules, units};
use crate::work::{NOON, Step, module, movement_id, reserve, settle};

fn both_sides() -> LimitRules {
    let received = Limit {
        side: Side::Receiver,
        ..limit("received", Period::Day, 1_000_000)
    };
    rules(
        vec![limit("sent", Period::Day, 1_000_000), received],
        empty_place(),
    )
}

/// A transfer from one of the two parties to the other.
fn between(from: &str, to: &str) -> LimitRequest {
    let mut request = movement("p2p_transfer", units("XOF", 10), NOON);
    let keys = |party: &str| BTreeMap::from([(Scope::Party, code(party))]);
    request.source.as_mut().unwrap().keys = keys(from);
    request.receiver.as_mut().unwrap().keys = keys(to);
    request.counterparty = Some(code(to));
    request
}

fn counted(db: &TestDb<'_>) -> String {
    db.ask("SELECT coalesce(sum(used), 0), coalesce(sum(reserved), 0) FROM pricing.counters")
}

// Verifies: PRL-033.
#[tokio::test(flavor = "multi_thread")]
async fn opposite_transfers_at_the_same_moment_all_end() {
    let db = migrated().await;
    let database = db.open("part_core");
    let rules = both_sides();
    let mut running = tokio::task::JoinSet::new();
    for number in 1..=24_u8 {
        let mut context = context(&database);
        let rules = rules.clone();
        let request = if number % 2 == 0 {
            between("first", "second")
        } else {
            between("second", "first")
        };
        running.spawn(async move {
            let id = movement_id(number);
            let answer = reserve(&mut context, &rules, &request, id, None).await;
            assert_eq!(answer, Ok(Reserved::Yes));
            assert_eq!(settle(&mut context, id, Step::Confirm).await, Ok(()));
        });
    }
    running.join_all().await;
    // Each of the two sent and received 120; four counters hold that.
    assert_eq!(counted(&db), "480|0");
}

// Verifies: PRL-032.
#[tokio::test]
async fn a_stop_before_the_end_of_the_transaction_holds_nothing() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = both_sides();
    let request = between("first", "second");
    let id = movement_id(1);
    let (module, rates) = (&module(NOON), &ReferenceRates::default());
    let stop = || PricingError::Db(DbError::Form { query: "stop" });
    let (rules_of, request_of) = (&rules, &request);
    let stopped: Result<(), PricingError> = context
        .transaction_boxed(
            Cause::operation("pricing.ReserveLimits"),
            |tx: &mut Tx<'_>| {
                Box::pin(async move {
                    let locked = module
                        .lock_limits(tx, rules_of, rates, request_of.clone())
                        .await?;
                    let answer = module.reserve_limits(tx, rates, locked, id, None).await?;
                    assert_eq!(answer, Reserved::Yes);
                    Err(stop())
                })
            },
        )
        .await;
    assert_eq!(stopped, Err(stop()));
    assert_eq!(counted(&db), "0|0");
    let again = reserve(&mut context, &rules, &request, id, None).await;
    assert_eq!(again, Ok(Reserved::Yes));
}

// Verifies: PRL-032.
#[tokio::test]
async fn what_a_stopped_process_left_reserved_is_given_back_by_another() {
    let db = migrated().await;
    let rules = both_sides();
    let id = movement_id(1);
    {
        let mut first = db.context("part_core");
        let request = between("first", "second");
        let answer = reserve(&mut first, &rules, &request, id, None).await;
        assert_eq!(answer, Ok(Reserved::Yes));
    }
    assert_eq!(counted(&db), "0|20");
    let mut second = db.context("part_core");
    assert_eq!(settle(&mut second, id, Step::Release).await, Ok(()));
    assert_eq!(settle(&mut second, id, Step::Release).await, Ok(()));
    assert_eq!(counted(&db), "0|0");
    assert_eq!(
        settle(&mut second, id, Step::Confirm).await,
        Err(PricingError::ChangedMeanwhile)
    );
}
