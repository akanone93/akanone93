// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The cover of a payment and the merchant advance.

#[path = "../fixed/mod.rs"]
mod fixed;

use fixed::{ONE, power, root};
use jiff::civil::date;
use kit_ids::{LoanId, MovementId, PartyId};
use kit_money::Money;
use lending::LendingProductKind;
use lending::ports::{Moved, Paid, Received};
use serde_json::json;

use crate::fakes::{PERSON, WALLET, xaf};
use crate::world::World;

const LOAN: &str = "lon_01m8qedc00e008000000000001";

// Verifies: LND-100.
// Example: LND-100/a.
#[tokio::test]
async fn a_cover_shows_its_whole_cost_and_borrows_nothing() {
    let world = World::staged("a cover product").await;
    world
        .outside
        .change_terms(|terms| terms.store_rules.clear());
    let ask = |amount: &str| {
        let lacking = json!({"currencyCode": "XAF", "minorUnits": amount});
        world.call("CheckCover", json!({"lacking": lacking}))
    };
    let cover = ask("50000").await.unwrap();
    assert_eq!(cover["total"]["minorUnits"], "52500");
    assert_eq!(cover["fee"]["minorUnits"], "2500", "{cover}");
    // A second calculation: 500 lent, 525 back after 30 days; 81.05 % when shown.
    let value = i128::from(cover["yearlyCost"]["value"].as_i64().unwrap());
    let day = root(ONE + ONE / 20, 30);
    let second = (power(day, 365) - ONE) / (ONE / 1_000_000);
    assert!((value - second).abs() <= 1, "{value} {second}");
    assert_eq!((value + 50) / 100, 8_105);
    for outside in ["9999", "100001"] {
        assert_eq!(ask(outside).await.unwrap().get("total"), None, "{outside}");
    }
    assert_eq!(world.count("lending.loan"), 0);
    assert_eq!(world.count("lending.exposure"), 0);
    world.outside.change_facts(PERSON, |f| f.active = false);
    assert_eq!(ask("50000").await.unwrap().get("total"), None);
}

/// A loan of an advance that owes 100000 with a permission on a wallet.
pub(crate) async fn advance() -> World {
    let world = World::staged("a loan").await;
    world.outside.change_terms(|terms| {
        terms.products[0].kind = LendingProductKind::MerchantAdvance;
    });
    world.by_the_owner(&format!(
        "UPDATE lending.loan SET auto_state = 'on', auto_source = '{WALLET}', \
         mandate_ref = 'mandate-1'"
    ));
    world
}

// Verifies: LND-102.
// Example: LND-102/a.
#[tokio::test]
async fn a_paid_batch_is_taken_from_once() {
    let world = advance().await;
    let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), 600),
        authorised_on: date(2026, 12, 1),
        source: WALLET.to_owned(),
        kind: Paid::Repayment,
    };
    let merchant = PartyId::parse(PERSON).unwrap();
    {
        let mut outside = world.outside.get();
        outside.repayments.insert(movement, paid);
        let batch = (merchant, Money::new(xaf(), 4_000));
        outside.batches.insert("batch-1".to_owned(), batch);
        outside.next = Moved::Pending;
    }
    let mut context = world.context();
    // No answer yet: the share is kept and nothing is taken a second time.
    let first = world.module.follow_batch(&mut context, "batch-1").await;
    assert!(first.is_err());
    let done = crate::fakes::completed(date(2026, 12, 1));
    for moved in world.outside.get().movements.values_mut() {
        *moved = done.clone();
    }
    for _ in 0..2 {
        let again = world.module.follow_batch(&mut context, "batch-1").await;
        again.unwrap();
    }
    assert_eq!(world.outside.get().sent.len(), 1);
    assert_eq!(world.outside.get().sent[0].amount.minor_units(), 600);
    let stands = "SELECT state || ' ' || amount FROM lending.batch_debit";
    assert_eq!(world.db.ask(stands), "done 600");
    let more = format!(
        "INSERT INTO lending.batch_debit (loan_id, batch_id, amount) VALUES ('{LOAN}', 'b', \
         200000)"
    );
    assert!(world.by_the_module(&more).contains("no such debit"));
}

// Verifies: LND-103.
#[tokio::test]
async fn an_advance_past_its_longest_time_falls_due_at_once() {
    let world = advance().await;
    world
        .outside
        .change_terms(|terms| terms.products[0].advance_max_days = 10);
    let run = async |day: u8| {
        world.outside.get().today = date(2026, 12, i8::try_from(day).unwrap());
        let ask = kit_contract::testing::Ask::new(
            crate::world::operation("RunDayEnd"),
            kit_contract::Caller::System,
        );
        let request = json!({"businessDate": format!("2026-12-{day:02}")});
        let done = world.call_as(ask.unwrap(), "RunDayEnd", request).await;
        assert!(done.is_ok(), "{done:?}");
    };
    run(10).await;
    let state = "SELECT state FROM lending.loan";
    assert_eq!(world.db.ask(state), "active");
    run(11).await;
    assert_eq!(world.db.ask(state), "overdue");
    let rows = "SELECT string_agg((r->>'due') || ' ' || (r->>'principal'), ',') \
         FROM lending.loan, jsonb_array_elements(schedule) AS r";
    assert_eq!(world.db.ask(rows), "2026-12-11 100000");
}
