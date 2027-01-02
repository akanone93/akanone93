// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Repayment: the order of the parts, too much paid, a repayment and an accrual, and the
//! automatic debit.

use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use jiff::civil::{Date, date};
use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_flow::Boundaries;
use kit_ids::{LoanId, MovementId};
use kit_money::Money;
use lending::accrual::{Owed, Part, allocate};
use lending::ports::{Paid, Received};
use serde_json::{Value, json};

use crate::fakes::{WALLET, xaf};
use crate::stops::StopAt;
use crate::world::{World, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

fn movement(number: u8) -> MovementId {
    MovementId::parse(&format!("mov_01m8qedc00e00800000000000{number}")).unwrap()
}

/// `movement` has completed a repayment of the loan.
fn received(world: &World, number: u8, amount: i64, on: Date) -> MovementId {
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), amount),
        authorised_on: on,
        source: WALLET.to_owned(),
        kind: Paid::Repayment,
    };
    world
        .outside
        .get()
        .repayments
        .insert(movement(number), paid);
    movement(number)
}

async fn follow(world: &World, id: MovementId) -> Result<(), String> {
    let done = world
        .module
        .follow_repayment(&mut world.context(), id)
        .await;
    done.map_err(|refusal| format!("{refusal:?}"))
}

fn balances(world: &World) -> String {
    world.db.ask(
        "SELECT state || ' ' || outstanding || ' ' || interest_due || ' ' || penalty_due \
         FROM lending.loan",
    )
}

// Verifies: LND-065.
// Example: LND-065/a.
#[test]
fn the_parts_of_a_payment_add_up_to_it() {
    let order = [Part::Costs, Part::Penalty, Part::Interest, Part::Principal];
    let owed = Owed {
        costs: 0,
        penalty: 1_500,
        interest: 17_903,
        principal: 814_597,
    };
    let (paid, rest) = allocate(50_000, &owed, &order);
    assert_eq!(
        (paid.penalty, paid.interest, paid.principal, rest),
        (1_500, 17_903, 30_597, 0)
    );
    for amount in [0, 1, 1_499, 1_501, 19_403, 834_000, 834_001, i64::MAX] {
        let (paid, rest) = allocate(amount, &owed, &order);
        assert_eq!(paid.total().unwrap() + rest, amount);
    }
}

// Verifies: LND-064, LND-065.
#[tokio::test(flavor = "multi_thread")]
async fn a_repayment_books_once_and_too_much_goes_back() {
    let world = World::staged("a loan").await;
    world.outside.get().today = date(2026, 12, 11);
    let first = received(&world, 1, 40_000, date(2026, 12, 11));
    let (one, two) = tokio::join!(follow(&world, first), follow(&world, first));
    one.unwrap();
    two.unwrap();
    // Before the due date a part above what is due pays the interest to the day first.
    assert_eq!(balances(&world), "active 60658 0 0");
    assert_eq!(world.count("lending.allocation"), 1);
    assert_eq!(world.count("lending.accrual"), 1);
    let second = received(&world, 2, 70_000, date(2026, 12, 11));
    follow(&world, second).await.unwrap();
    assert_eq!(balances(&world), "repaid 0 0 0");
    assert_eq!(
        world
            .db
            .ask("SELECT sum(excess)::text FROM lending.allocation"),
        "9342"
    );
    world.module.tidy(&mut world.context()).await.unwrap();
    world.module.tidy(&mut world.context()).await.unwrap();
    let outside = world.outside.get();
    // The accrued interest is posted once, and the excess goes back once.
    let of = |kind: &str| {
        let sent = outside.sent.iter().filter(|p| p.kind == kind);
        sent.map(|p| p.amount.minor_units()).collect::<Vec<_>>()
    };
    assert_eq!(of("loan_excess_return"), [9_342]);
    assert_eq!(of("interest").len(), 1);
    assert_eq!(outside.sent.len(), 2);
    drop(outside);
    for statement in [
        "UPDATE lending.loan SET outstanding = 5",
        "UPDATE lending.loan SET interest_due = 5",
        "UPDATE lending.allocation SET principal = 0",
        "DELETE FROM lending.allocation",
    ] {
        assert!(!world.by_the_module(statement).is_empty(), "{statement}");
    }
}

// Verifies: LND-063, LND-066.
#[tokio::test(flavor = "multi_thread")]
async fn a_repayment_and_an_accrual_of_the_same_days_count_each_day_once() {
    let world = World::staged("a loan").await;
    world.outside.get().today = date(2027, 1, 5);
    // Booked after the due date, authorised on it: nothing is late.
    world.by_the_owner("UPDATE lending.loan SET state = 'overdue'");
    let first = received(&world, 1, 51_000, date(2026, 12, 31));
    let second = received(&world, 2, 1_000, date(2026, 12, 31));
    let (one, two) = tokio::join!(follow(&world, first), follow(&world, second));
    one.unwrap();
    two.unwrap();
    assert!(
        balances(&world).starts_with("active "),
        "{}",
        balances(&world)
    );
    assert_eq!(world.count("lending.accrual WHERE NOT correction"), 1);
    // A day before the last one counted is booked without counting the days again.
    let late = received(&world, 3, 1_000, date(2026, 12, 20));
    follow(&world, late).await.unwrap();
    assert_eq!(world.count("lending.accrual WHERE NOT correction"), 1);
    assert_eq!(
        world.db.ask("SELECT (sum(amount) = sum(costs + penalty + interest + principal + excess))::text FROM lending.allocation"),
        "true"
    );
    let future = received(&world, 4, 1_000, date(2027, 1, 6));
    assert!(follow(&world, future).await.is_err());
    let mut other = world.outside.get().repayments[&movement(1)].clone();
    other.amount = Money::new(kit_money::Currency::parse("JPY").unwrap(), 5);
    world.outside.get().repayments.insert(movement(5), other);
    assert!(follow(&world, movement(5)).await.is_err());
    assert_eq!(world.count("lending.allocation"), 3);
}

async fn auto(world: &World, enabled: bool) -> Result<Value, String> {
    let ask = Ask::new(operation("SetAutoRepayment"), Caller::Customer)
        .unwrap()
        .showing(&[Approval::Approve]);
    let mut request = json!({"loanId": LOAN, "enabled": enabled, "partialAllowed": enabled});
    if enabled {
        request["sourceRef"] = json!(WALLET);
    }
    world.call_as(ask, "SetAutoRepayment", request).await
}

// Verifies: LND-060, LND-061, LND-062.
// Example: LND-062/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_debit_keeps_the_floor_and_runs_once_for_a_slot() {
    let world = World::staged("a loan").await;
    auto(&world, true).await.unwrap();
    world.outside.get().today = date(2026, 12, 31);
    world.outside.get().available = Some(30_500);
    world.outside.get().answers = false;
    let (mut a, mut b) = (world.context(), world.context());
    let (one, two) = tokio::join!(
        world.module.run_debits(&mut a, 0),
        world.module.run_debits(&mut b, 0)
    );
    one.unwrap();
    two.unwrap();
    // Unknown: the open debit is asked about and no other one is made.
    for slot in [0, 1, 2] {
        world
            .module
            .run_debits(&mut world.context(), slot)
            .await
            .unwrap();
    }
    assert_eq!(world.count("lending.debit"), 1);
    assert_eq!(
        world.count("lending.debit WHERE amount = 30000 AND floor = 500"),
        1
    );
    assert!(world.outside.get().sent.len() <= 1);
    world.outside.get().answers = true;
    world.outside.get().next = lending::ports::Moved::Ended("refused");
    world
        .module
        .run_debits(&mut world.context(), 0)
        .await
        .unwrap();
    world
        .module
        .run_debits(&mut world.context(), 0)
        .await
        .unwrap();
    assert_eq!(world.outside.get().sent.len(), 1);
    assert_eq!(world.count("lending.debit WHERE state = 'failed'"), 1);
    // Nothing above the floor, nothing taken; after its end nothing runs.
    world.outside.get().available = Some(500);
    world
        .module
        .run_debits(&mut world.context(), 1)
        .await
        .unwrap();
    auto(&world, false).await.unwrap();
    world.outside.get().available = Some(100_000);
    world
        .module
        .run_debits(&mut world.context(), 2)
        .await
        .unwrap();
    assert_eq!(world.count("lending.debit"), 1);
    assert_eq!(world.outside.get().ended, ["mandate-1"]);
}

// Verifies: LND-061.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_a_debit_takes_once() {
    for nth in 1..40 {
        let world = World::staged("a loan").await;
        auto(&world, true).await.unwrap();
        world.outside.get().today = date(2026, 12, 31);
        let paid = received(&world, 1, 51_000, date(2026, 12, 31));
        assert_eq!(paid, movement(1));
        let mut watched = world.module.clone();
        watched.watched_by(Boundaries::watched(Arc::new(StopAt(AtomicU32::new(nth)))));
        let mut context = world.context();
        let mut first = tokio::task::JoinSet::new();
        first.spawn(async move { watched.run_debits(&mut context, 0).await });
        let done = first.join_next().await.unwrap();
        world
            .module
            .run_debits(&mut world.context(), 0)
            .await
            .unwrap();
        assert_eq!(
            world.count("lending.debit WHERE state = 'done'"),
            1,
            "stop {nth}"
        );
        assert_eq!(world.count("lending.allocation"), 1, "stop {nth}");
        assert_eq!(world.outside.get().sent.len(), 1, "stop {nth}");
        if done.is_ok() {
            assert!(nth > 1);
            return;
        }
    }
    panic!("never ran through");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_loan_a_part_payment_and_an_unknown_product_are_refused_and_change_nothing() {
    let loan = json!({"loanId": LOAN});
    let amount = json!({"currencyCode": "XAF", "minorUnits": "50"});
    let auto = json!({"loanId": LOAN, "enabled": true, "partialAllowed": true,
        "sourceRef": WALLET});
    let product = json!({"productCode": "nothing", "language": "en"});
    let eligibility = json!({"productCode": "nothing", "term": 6,
        "amount": {"currencyCode": "XAF", "minorUnits": "100000"}});
    // Verifies: LND-063, LND-005, VER-005.
    for (given, name, request, code) in [
        (
            "a closed loan",
            "PrepareRepayment",
            loan.clone(),
            "WLT-1961",
        ),
        ("a closed loan", "SetAutoRepayment", auto, "WLT-1961"),
        (
            "no part payment",
            "PrepareRepayment",
            json!({"loanId": LOAN, "amount": amount}),
            "WLT-1963",
        ),
        ("", "StartApplication", product, "WLT-1950"),
        ("", "CheckEligibility", eligibility, "WLT-1950"),
    ] {
        let world = World::staged(given).await;
        let state = || {
            let loans = "SELECT coalesce(string_agg(l::text, ';'), '') FROM lending.loan AS l";
            (
                world.picture(),
                world.db.ask(loans),
                world.count("lending.kit_outbox"),
            )
        };
        let before = state();
        let ask = crate::world::customer(name);
        let ask = if name == "SetAutoRepayment" {
            ask.showing(&[Approval::Approve])
        } else {
            ask
        };
        let refused = world.call_as(ask, name, request).await;
        assert_eq!(refused.unwrap_err(), code, "{name}");
        assert_eq!(state(), before, "{name}");
    }
}
