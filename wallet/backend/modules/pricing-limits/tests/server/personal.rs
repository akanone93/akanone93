// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Own limits and temporary limits over the real database.

use kit_db::{Cause, Context, Tx};
use pricing_limits::{
    Group, Limit, LimitRules, OwnChange, OwnLimitChange, Period, PricingError, PricingRefusal,
    Reached, ReferenceRates, Remaining, TemporaryGrant, Verdict,
};

use crate::harness::{TestDb, migrated};
use crate::limits_database::write;
use crate::support::{at, code, empty_place, facts, limit, movement, rules, rules_with_own, units};
use crate::work::{NOON, check, module, movement_id, reserve};

async fn set(
    context: &mut Context,
    rules: &LimitRules,
    time: &str,
    maximum: Option<i64>,
) -> Result<OwnChange, PricingError> {
    let module = &module(time);
    let change = &OwnLimitChange {
        party: code("sender"),
        group: code("payments"),
        period: Period::Day,
        maximum: maximum.map(|amount| units("XOF", amount)),
        raise_delay: 3_600_000,
    };
    context
        .transaction_boxed(
            Cause::operation("pricing.SetOwnLimit"),
            |tx: &mut Tx<'_>| Box::pin(module.set_own_limit(tx, rules, change)),
        )
        .await
}

async fn reached(context: &mut Context, rules: &LimitRules, time: &str) -> Option<Reached> {
    let request = movement("p2p_transfer", units("XOF", 3_000), time);
    let verdict = check(context, rules, &request, None).await;
    verdict.refusal.map(|refusal| refusal.reached)
}

fn own_rules() -> LimitRules {
    let group = Group {
        code: code("payments"),
        movement_types: None,
    };
    rules_with_own(
        vec![limit("day", Period::Day, 100_000)],
        empty_place(),
        vec![group],
    )
}

fn amount_of(db: &TestDb<'_>) -> String {
    db.ask("SELECT amount, waiting_amount FROM pricing.own_limits")
}

// Verifies: PRL-040, PRL-041.
// Example: PRL-041/a.
#[tokio::test]
async fn a_lower_own_limit_holds_at_once_and_a_raise_waits() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = own_rules();
    assert_eq!(
        set(&mut context, &rules, NOON, Some(1_000)).await,
        Ok(OwnChange::Now)
    );
    assert!(matches!(
        reached(&mut context, &rules, NOON).await,
        Some(Reached::OwnLimit { .. })
    ));
    let raised = set(&mut context, &rules, NOON, Some(5_000)).await;
    assert!(matches!(raised, Ok(OwnChange::Waits { .. })));
    assert!(matches!(
        reached(&mut context, &rules, NOON).await,
        Some(Reached::RaiseWaiting { .. })
    ));
    let later = "2027-01-10T13:00:00.000Z";
    assert_eq!(reached(&mut context, &rules, later).await, None);
    assert_eq!(amount_of(&db), "1000|5000");
}

// Verifies: PRL-041, PRL-042.
// Example: PRL-042/a.
#[tokio::test]
async fn a_waiting_raise_is_cancelled_and_two_changes_leave_the_stricter_one() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = own_rules();
    set(&mut context, &rules, NOON, Some(1_000)).await.unwrap();
    set(&mut context, &rules, NOON, Some(5_000)).await.unwrap();
    let party = code("sender");
    let module = &module(NOON);
    let dropped: Result<u64, PricingError> = context
        .transaction_boxed(
            Cause::operation("pricing.CancelLimitRaise"),
            |tx: &mut Tx<'_>| Box::pin(module.cancel_waiting_raises(tx, &party)),
        )
        .await;
    assert_eq!(dropped, Ok(1));
    assert_eq!(amount_of(&db), "1000|");
    let (mut one, mut other) = (db.context("part_core"), db.context("part_core"));
    let (lower, higher) = tokio::join!(
        set(&mut one, &rules, NOON, Some(100)),
        set(&mut other, &rules, NOON, Some(500)),
    );
    lower.unwrap();
    higher.unwrap();
    assert_eq!(db.ask("SELECT amount FROM pricing.own_limits"), "100");
}

// Verifies: PRL-041.
#[tokio::test]
async fn the_database_refuses_a_raise_that_does_not_wait() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    set(&mut context, &own_rules(), NOON, Some(1_000))
        .await
        .unwrap();
    for statement in [
        "UPDATE pricing.own_limits SET amount = 1001",
        "UPDATE pricing.own_limits SET amount = NULL",
        "UPDATE pricing.own_limits SET waiting_amount = 9, waiting_from = changed_at - interval '1 s'",
    ] {
        let error = write(&db, statement).expect_err(statement);
        assert!(error.contains("own_limits_raise"), "{error}");
    }
}

// Verifies: PRL-043.
#[tokio::test]
async fn staff_grant_a_higher_limit_to_one_customer_for_a_time_with_two_people() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 1_000)], empty_place());
    let request = movement("p2p_transfer", units("XOF", 3_000), NOON);
    let facts = &facts("p2p_transfer");
    let place = &empty_place();
    let module = &module(NOON);
    for (second, expected) in [("staff_a", false), ("staff_b", true)] {
        let grant = &TemporaryGrant {
            party: code("sender"),
            limit: code("day"),
            maximum: 4_000,
            until: at("2027-01-11T12:00:00.000Z"),
            reason: "a large purchase",
            requested_by: "staff_a",
            confirmed_by: second,
            facts,
            place,
        };
        let rules = &rules;
        let done: Result<(), PricingError> = context
            .transaction_boxed(
                Cause::operation("pricing.GrantTemporaryLimit"),
                |tx: &mut Tx<'_>| Box::pin(module.grant_temporary_limit(tx, rules, grant)),
            )
            .await;
        assert_eq!(done.is_ok(), expected);
    }
    assert_eq!(
        check(&mut context, &rules, &request, None).await.refusal,
        None
    );
    let after = movement(
        "p2p_transfer",
        units("XOF", 3_000),
        "2027-01-12T12:00:00.000Z",
    );
    assert!(
        check(&mut context, &rules, &after, None)
            .await
            .refusal
            .is_some()
    );
}

// Verifies: PRL-039.
#[tokio::test]
async fn what_is_left_and_when_it_is_free_come_from_the_counters() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 5_000)], empty_place());
    let first = movement("p2p_transfer", units("XOF", 4_800), NOON);
    reserve(&mut context, &rules, &first, movement_id(1), None)
        .await
        .unwrap();
    let request = movement("p2p_transfer", units("XOF", 1), NOON);
    let (module, rates) = (&module(NOON), &ReferenceRates::default());
    let (rules, request) = (&rules, &request);
    let left: Result<Vec<Remaining>, PricingError> = context
        .transaction_boxed(
            Cause::operation("pricing.GetRemainingLimits"),
            |tx: &mut Tx<'_>| Box::pin(module.remaining_limits(tx, rules, rates, request, None)),
        )
        .await;
    let left = left.unwrap();
    assert_eq!((left.len(), left[0].maximum, left[0].left), (1, 5_000, 200));
    assert!(left[0].free_at.is_some());
}

// Verifies: PRL-030.
#[tokio::test]
async fn an_amount_below_the_minimum_names_the_smallest_amount() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let least = Limit {
        minimum: Some(100),
        ..limit("payment", Period::Movement, 5_000)
    };
    let rules = &rules(vec![least], empty_place());
    let request = &movement("p2p_transfer", units("XOF", 99), NOON);
    let (module, rates) = (&module(NOON), &ReferenceRates::default());
    let answer: Result<Verdict, PricingError> = context
        .transaction_boxed(
            Cause::operation("pricing.CheckLimits"),
            |tx: &mut Tx<'_>| Box::pin(module.check_limits(tx, rules, rates, request, None)),
        )
        .await;
    let smallest = units("XOF", 100);
    assert_eq!(
        answer,
        Err(PricingRefusal::BelowMinimum { smallest }.into())
    );
}
