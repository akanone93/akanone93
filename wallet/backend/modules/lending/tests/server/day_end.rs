// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The day-end: once for each loan and date, penalties and their bounds, the allowance,
//! reminders and death.

use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::fakes::PERSON;
use crate::world::{World, operation};

/// The loan of 100000 with instalments of 50000 and 1000 due 2026-12-31 and 2027-01-31,
/// without interest by day.
async fn loan() -> World {
    let world = World::staged("a loan").await;
    world.outside.change_terms(|terms| {
        for product in &mut terms.products {
            product.interest = lending::LendingInterestMethod::Flat;
        }
    });
    world
}

async fn run(world: &World, key: u32, today: &str, on: &str) -> Result<Value, String> {
    world.outside.get().today = today.parse().unwrap();
    let ask = Ask::new(operation("RunDayEnd"), Caller::System).unwrap();
    let key = format!("01890000-0000-7000-9000-{key:012x}");
    let call = ask.call().unwrap();
    let call = call.with_key(kit_contract::UuidText::parse(&key).unwrap());
    let body = kit_contract::Body::new(json!({"businessDate": on}));
    let done = crate::suite::dispatch(world, &call, "RunDayEnd", body).await;
    done.map(kit_contract::Body::into_value)
        .map_err(|halted| crate::world::code_of(&halted))
}

async fn day(world: &World, key: u32, on: &str) {
    run(world, key, on, on).await.unwrap();
}

fn read(world: &World, what: &str) -> String {
    world.db.ask(&format!("SELECT {what} FROM lending.loan"))
}

const STANDS: &str = "state || ' ' || days_late || ' ' || coalesce(arrears_class, '-') || ' ' \
     || interest_due || ' ' || penalty_due";

// Verifies: LND-080, LND-082, LND-120.
// Example: LND-120/a.
#[tokio::test]
async fn a_day_runs_once_for_each_loan_whatever_the_clock_does() {
    let world = loan().await;
    day(&world, 1, "2026-12-31").await;
    assert_eq!(read(&world, STANDS), "overdue 1 late_1_30 1000 0");
    // The same date again under another key, an earlier date and a date to come.
    assert_eq!(
        run(&world, 2, "2026-12-31", "2026-12-31").await,
        Ok(json!({}))
    );
    assert_eq!(
        run(&world, 3, "2026-12-31", "2026-12-20").await,
        Ok(json!({}))
    );
    let ahead = run(&world, 4, "2026-12-31", "2027-03-01").await;
    assert_eq!(ahead, Err("WLT-0002".to_owned()));
    assert_eq!(read(&world, "day_done::text"), "2026-12-31");
    assert_eq!(world.count("lending.accrual"), 1);
    // Days that were left out: 7 days after 3 of grace on 51000 at 0.1% a day.
    day(&world, 5, "2027-01-10").await;
    assert_eq!(read(&world, STANDS), "overdue 11 late_1_30 1000 357");
    day(&world, 6, "2027-01-10").await;
    assert_eq!(world.count("lending.penalty"), 1);
}

// Verifies: LND-080, LND-082, LND-120.
#[tokio::test(flavor = "multi_thread")]
async fn two_programs_charge_a_day_once_and_the_cap_holds() {
    let world = loan().await;
    let both = tokio::join!(
        run(&world, 1, "2027-01-10", "2027-01-10"),
        run(&world, 2, "2027-01-10", "2027-01-10")
    );
    assert!(both.0.is_ok() && both.1.is_ok(), "{both:?}");
    assert_eq!(world.count("lending.penalty"), 1);
    assert_eq!(read(&world, "penalty_due::text"), "357");
    day(&world, 3, "2027-12-31").await;
    // 10% of what is overdue: 102000, and no penalty on the 357.
    assert_eq!(read(&world, "penalty_due::text"), "10200");
    assert_eq!(read(&world, "arrears_class"), "late_90_plus");
    let more = "INSERT INTO lending.penalty (loan_id, number, business_date, base, cap, \
         fraction, amount, total, correction, charity) SELECT id, 3, '2028-01-01', 102000, \
         10200, 0, 1, 10201, false, false FROM lending.loan";
    assert!(world.by_the_module(more).contains("no such penalty"));
    let less = "UPDATE lending.loan SET penalty_due = 0";
    assert!(world.by_the_module(less).contains("follows a booked row"));
}

// Verifies: LND-086, LND-087.
#[tokio::test]
async fn nothing_arises_after_a_stop_or_a_death() {
    let world = loan().await;
    day(&world, 1, "2026-12-31").await;
    world.outside.get().deceased = None;
    let party = PartyId::parse(PERSON).unwrap();
    let asked = world.module.follow_party(&mut world.context(), party).await;
    assert!(asked.is_err());
    assert_eq!(read(&world, "frozen::text"), "false");
    world.outside.get().deceased = Some(true);
    world
        .module
        .follow_party(&mut world.context(), party)
        .await
        .unwrap();
    day(&world, 2, "2027-02-15").await;
    assert_eq!(read(&world, "penalty_due || ' ' || interest_due"), "0 1000");
    assert_eq!(read(&world, "review_reason"), "deceased");
    let thaw = "UPDATE lending.loan SET frozen = false";
    assert!(world.by_the_module(thaw).contains("stays"));

    let world = loan().await;
    world.outside.get().today = "2026-12-31".parse().unwrap();
    let ask = Ask::new(operation("StopPenalty"), Caller::Staff).unwrap();
    let ask = ask.showing(&[Approval::Reason]);
    let request = json!({"loanId": "lon_01m8qedc00e008000000000001", "reasonCode": "agreed"});
    world.outside.get().related = Some(true);
    let own = world
        .call_as(ask.clone(), "StopPenalty", request.clone())
        .await;
    assert_eq!(own, Err("WLT-1966".to_owned()));
    world.outside.get().related = Some(false);
    world.call_as(ask, "StopPenalty", request).await.unwrap();
    day(&world, 3, "2027-02-15").await;
    assert_eq!(read(&world, "penalty_due::text"), "0");
}

// Verifies: LND-081.
#[tokio::test]
async fn a_large_change_of_the_allowance_waits_and_is_booked_once() {
    let world = loan().await;
    day(&world, 1, "2026-12-31").await;
    let row = "SELECT state || ' ' || total || ' ' || change FROM lending.allowance";
    // 5% of 101000.
    assert_eq!(world.db.ask(row), "held 5050 5050");
    let tidy = || async { world.module.tidy(&mut world.context()).await.unwrap() };
    tidy().await;
    assert_eq!(world.outside.get().provisions, []);
    let alone = "UPDATE lending.allowance SET state = 'open', released_by = 'stf_a', \
         second_by = 'stf_a'";
    assert!(world.by_the_module(alone).contains("check constraint"));
    let ask = Ask::new(operation("ReleaseAllowance"), Caller::Staff).unwrap();
    let ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
    let release = |amount: &str| {
        json!({"businessDate": "2026-12-31", "reasonCode": "checked",
            "change": {"currencyCode": "XAF", "minorUnits": amount}})
    };
    let other = world
        .call_as(ask.clone(), "ReleaseAllowance", release("5051"))
        .await;
    assert!(other.is_err());
    world
        .call_as(ask, "ReleaseAllowance", release("5050"))
        .await
        .unwrap();
    tidy().await;
    tidy().await;
    assert_eq!(world.outside.get().provisions.len(), 1);
    assert_eq!(world.db.ask(row), "booked 5050 5050");
}

// Verifies: LND-083, LND-084, LND-081.
// Example: LND-083/a.
#[tokio::test]
async fn a_reminder_waits_for_the_day_and_charges_are_posted_once() {
    let world = loan().await;
    day(&world, 1, "2026-12-31").await;
    let tidy = || async { world.module.tidy(&mut world.context()).await.unwrap() };
    world.outside.get().minute = 21 * 60;
    tidy().await;
    assert_eq!(world.outside.get().reminders, []);
    world.outside.get().minute = 8 * 60;
    tidy().await;
    tidy().await;
    let outside = world.outside.get();
    assert_eq!(outside.reminders.len(), 1);
    assert_eq!(outside.reminders[0].1, "arrears");
    assert_eq!(outside.sent.len(), 1);
    assert_eq!(outside.sent[0].amount.minor_units(), 1000);
    assert_eq!(outside.sent[0].account, "income");
}
