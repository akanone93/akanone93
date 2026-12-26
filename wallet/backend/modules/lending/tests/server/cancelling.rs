// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cancellation, a shorter term, another payer and a repayment at a lender.

use jiff::civil::{Date, date};
use kit_contract::Caller;
use kit_contract::testing::Ask;
use kit_ids::{LoanId, MovementId};
use kit_money::Money;
use lending::ports::{Accepted, Paid, Received};
use serde_json::json;

use crate::fakes::{PERSON, WALLET, xaf};
use crate::staff_stops::everywhere;
use crate::world::{World, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

fn payment(world: &World, number: u8, amount: i64, on: Date, kind: Paid) -> MovementId {
    let movement = format!("mov_01m8qedc00e00800000000000{number}");
    let movement = MovementId::parse(&movement).unwrap();
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), amount),
        authorised_on: on,
        source: WALLET.to_owned(),
        kind,
    };
    let mut outside = world.outside.get();
    outside.repayments.insert(movement, paid.clone());
    outside.waiting.insert(movement, paid);
    movement
}

async fn follow(world: &World, movement: MovementId) -> Result<(), String> {
    let mut context = world.context();
    let done = world.module.follow_repayment(&mut context, movement).await;
    done.map_err(|refused| format!("{refused:?}"))
}

async fn tidy(world: &World) {
    world.module.tidy(&mut world.context()).await.unwrap();
}

/// Cancels the loan of the world on a day; its total is 100000 with no fee taken.
async fn notice(world: &World, on: Date) -> Result<serde_json::Value, String> {
    world.outside.get().today = on;
    world.call("CancelLoan", json!({"loanId": LOAN})).await
}

// Verifies: LND-071.
// Example: LND-071/b.
#[tokio::test]
async fn a_notice_within_the_period_asks_what_was_lent_and_used() {
    let world = World::staged("a loan").await;
    assert_eq!(
        notice(&world, date(2026, 12, 16)).await,
        Err("WLT-1960".to_owned())
    );
    let given = notice(&world, date(2026, 12, 11)).await.unwrap();
    // 100000 at 24 % for ten days: 100000 * 0.24 * 10 / 365 = 657.53.
    assert_eq!(given["total"]["minorUnits"], "100658");
    assert_eq!(given["returnBy"], "2027-01-10");
    // Given again it is the same notice.
    assert_eq!(notice(&world, date(2026, 12, 12)).await.unwrap(), given);
    assert_eq!(world.count("lending.cancellation"), 1);
    // A sum that differs by one ends nothing and raises a signal.
    let on = date(2026, 12, 12);
    let short = payment(&world, 1, 100_657, on, Paid::Cancellation);
    assert!(follow(&world, short).await.is_err());
    assert_eq!(world.outside.get().signals.len(), 1);
    let exact = payment(&world, 2, 100_658, on, Paid::Cancellation);
    follow(&world, exact).await.unwrap();
    follow(&world, exact).await.unwrap();
    let stands = "SELECT state || ' ' || outstanding FROM lending.loan";
    assert_eq!(world.db.ask(stands), "cancelled 0");
    let posted = "SELECT string_agg(origin || amount, ',') FROM lending.posting";
    assert_eq!(world.db.ask(posted), "cancel658");
}

// Verifies: LND-071, LND-073.
#[tokio::test]
async fn a_notice_without_money_lapses_and_the_customer_is_told_twice() {
    let world = World::staged("a loan").await;
    notice(&world, date(2026, 12, 11)).await.unwrap();
    let state = "SELECT l.state || ' ' || c.state || ' ' || l.outstanding FROM lending.loan AS l \
         JOIN lending.cancellation AS c ON c.loan_id = l.id";
    tidy(&world).await;
    world.outside.get().today = date(2027, 1, 10);
    tidy(&world).await;
    assert_eq!(world.db.ask(state), "active open 100000");
    world.outside.get().today = date(2027, 1, 11);
    tidy(&world).await;
    tidy(&world).await;
    assert_eq!(world.db.ask(state), "active lapsed 100000");
    let told: Vec<_> = world.outside.get().reminders.iter().map(|r| r.1).collect();
    assert_eq!(told, ["cancellation_return", "cancellation_lapsed"]);
    // The database takes no notice outside the period, whoever writes it.
    let late = format!(
        "INSERT INTO lending.cancellation (loan_id, notice_on, return_by, principal, fee_back, \
         interest, total) VALUES ('{LOAN}', '2027-01-11', '2027-02-11', 100000, 0, 0, 100000)"
    );
    assert!(world.by_the_module(&late).contains("no such cancellation"));
    let other = format!("UPDATE lending.loan SET schedule = '[]' WHERE id = '{LOAN}'");
    assert!(world.by_the_module(&other).contains("stays"));
}

// Verifies: LND-070.
#[tokio::test]
async fn a_part_repaid_early_keeps_the_instalment_and_shortens_the_term() {
    let world = World::staged("a loan").await;
    let paid = payment(&world, 1, 60_000, date(2026, 12, 1), Paid::Repayment);
    follow(&world, paid).await.unwrap();
    follow(&world, paid).await.unwrap();
    let rows = "SELECT string_agg((r->>'due') || ' ' || (r->>'principal'), ',') \
         FROM lending.loan, jsonb_array_elements(schedule) AS r";
    // One instalment of 51000 is enough for the 40000 that is left.
    assert_eq!(world.db.ask(rows), "2026-12-01 60000,2026-12-31 40000");
    assert_eq!(world.count("lending.reschedule"), 1);
    let kept = "SELECT jsonb_array_length(replaced)::text FROM lending.reschedule";
    assert_eq!(world.db.ask(kept), "2");
}

// Verifies: LND-067.
#[tokio::test]
async fn another_payer_sees_a_masked_name_and_the_amount_due_only() {
    let world = World::staged("a loan").await;
    world.outside.get().today = date(2026, 12, 31);
    let ask = |request| {
        let agent = Ask::new(operation("PrepareRepayment"), Caller::Agent).unwrap();
        world.call_as(agent, "PrepareRepayment", request)
    };
    let quote = ask(json!({"loanId": LOAN})).await.unwrap();
    assert_eq!(quote["borrowerName"], "A*** B*** S***");
    assert_eq!(quote["total"]["minorUnits"], quote["dueNow"]["minorUnits"]);
    assert!(quote["principal"]["minorUnits"].is_null());
    // Nothing of the whole debt can be probed for.
    let more = json!({"loanId": LOAN, "amount": {"currencyCode": "XAF", "minorUnits": "60000"}});
    assert_eq!(ask(more).await, Err("WLT-1962".to_owned()));
    world.outside.get().name = None;
    assert!(ask(json!({"loanId": LOAN})).await.is_err());
    let own = world
        .call("PrepareRepayment", json!({"loanId": LOAN}))
        .await;
    assert!(own.unwrap().get("borrowerName").is_none(), "{PERSON}");
}

// Verifies: LND-069.
#[tokio::test]
async fn a_repayment_at_a_lender_is_booked_only_when_it_has_accepted() {
    for (says, captured) in [(Accepted::Yes, true), (Accepted::No, false)] {
        let world = World::staged("a loan").await;
        world.outside.change_terms(|terms| terms.connected = true);
        let movement = payment(&world, 1, 5_000, date(2026, 12, 1), Paid::Repayment);
        world.outside.get().lender_says = None;
        let mut context = world.context();
        world
            .module
            .follow_reserved(&mut context, movement)
            .await
            .unwrap();
        tidy(&world).await;
        // No answer: nothing is reported, and it is not sent a second time.
        assert_eq!(world.outside.get().reports_of_service, []);
        assert_eq!(world.outside.get().lender_got.len(), 1);
        world.outside.get().lender_has = Some(says);
        tidy(&world).await;
        tidy(&world).await;
        let reports = world.outside.get().reports_of_service.clone();
        assert_eq!(reports, [(movement, captured)]);
        assert_eq!(world.outside.get().signals.len(), usize::from(!captured));
        assert_eq!(world.count("lending.allocation"), 0);
        let change = "UPDATE lending.provider_repayment SET state = 'sending'";
        assert!(world.by_the_module(change).contains("stays"));
    }
}

// Verifies: LND-071, LND-073.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_a_notice_and_the_repeat_give_one_notice() {
    let shape = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
        || (SELECT string_agg(state || total || told::text, ',') FROM lending.cancellation)";
    let body = || json!({"loanId": LOAN});
    everywhere("CancelLoan", "a loan", shape, body).await;
}
