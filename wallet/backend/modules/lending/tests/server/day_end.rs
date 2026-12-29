// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The day-end: once for each loan and date, penalties and their bounds, the allowance,
//! reminders and death.

use kit_contract::testing::Ask;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use kit_contract::{Approval, Caller};
use kit_flow::Boundaries;
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::fakes::PERSON;
use crate::stops::StopAt;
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

// Verifies: LND-081, LND-083, LND-120.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_the_day_leaves_one_effect_after_the_repeat() {
    let shape = "SELECT (SELECT state || penalty_due || ' ' || interest_due || day_done \
         FROM lending.loan) || (SELECT count(*) FROM lending.accrual) \
         || (SELECT count(*) FROM lending.penalty) \
         || (SELECT string_agg(state, ',') FROM lending.posting) \
         || (SELECT string_agg(state || change, ',') FROM lending.allowance) \
         || (SELECT count(*) FROM lending.reminder WHERE sent) \
         || (SELECT count(*) FROM lending.kit_outbox)";
    let mut whole = None;
    for nth in 0..40_u32 {
        let world = loan().await;
        let mut watched = world.module.clone();
        // The first run has no stop and says how everything has to end.
        watched.watched_by(Boundaries::watched(Arc::new(StopAt(AtomicU32::new(nth)))));
        let stopped = World::with(&world, watched);
        let mut first = tokio::task::JoinSet::new();
        first.spawn(async move {
            day(&stopped, 1, "2027-01-10").await;
            stopped.module.tidy(&mut stopped.context()).await.unwrap();
        });
        let done = first.join_next().await.unwrap();
        day(&world, 1, "2027-01-10").await;
        world.module.tidy(&mut world.context()).await.unwrap();
        let found = world.db.ask(shape);
        assert_eq!(
            &found,
            whole.get_or_insert_with(|| found.clone()),
            "stop {nth}"
        );
        let keys = world.outside.get().movements.len();
        assert_eq!(keys, 2, "interest and penalty, stop {nth}");
        if nth > 0 && done.is_ok() {
            assert!(nth > 5, "too few boundaries");
            return;
        }
    }
    panic!("never ran through");
}

// Verifies: LND-120, LND-121.
#[tokio::test(flavor = "multi_thread")]
async fn loans_written_together_end_as_loans_written_alone() {
    const ALL: &str = "SELECT (SELECT jsonb_agg(to_jsonb(l) - 'cause_id' - 'version' ORDER BY id)::text \
        FROM lending.loan AS l WHERE id < 'lon_01m8qedc00e008000000000009') \
        || (SELECT jsonb_agg(to_jsonb(a) - 'cause_id' ORDER BY loan_id, number)::text \
            FROM lending.accrual AS a) \
        || (SELECT jsonb_agg(to_jsonb(r) - 'cause_id' ORDER BY loan_id, anchor, step)::text \
            FROM lending.reminder AS r) \
        || (SELECT string_agg(kind || subject || data, ',' ORDER BY subject, sequence) \
            FROM lending.kit_outbox)";
    let mut ends = Vec::new();
    for alone in [false, true] {
        let world = World::staged("two loans").await;
        if alone {
            // A loan of an unknown product: its page is not written together.
            world.seed(9, PERSON);
            world.loan_of(9);
            world.by_the_owner(
                "UPDATE lending.loan SET product_version = 9 \
                 WHERE id = 'lon_01m8qedc00e008000000000009'",
            );
        }
        let days = [
            "2026-12-02",
            "2026-12-20",
            "2026-12-28",
            "2026-12-29",
            "2026-12-31",
            "2027-01-02",
            "2027-01-03",
            "2027-02-03",
        ];
        for (key, on) in (1_u32..).zip(days) {
            assert_eq!(run(&world, key, on, on).await.is_err(), alone, "{on}");
        }
        assert_eq!(
            read(&world, "count(*) FILTER (WHERE day_done = '2027-02-03')"),
            "2"
        );
        ends.push(world.db.ask(ALL));
    }
    assert!(ends[0].contains("instalmentDue"), "{}", ends[0]);
    assert_eq!(ends[0], ends[1]);
}

// Verifies: LND-151.
#[tokio::test]
async fn a_lender_that_keeps_the_loans_is_not_replaced_here() {
    let world = World::staged("offered").await;
    world.outside.change_terms(|terms| terms.connected = true);
    let request = json!({"applicationId": crate::world::app(1), "contractHash": "0".repeat(64),
        "amount": {"currencyCode": "XAF", "minorUnits": "100000"}});
    let accepted = world.keyed(1, "AcceptOffer", request).await;
    assert_eq!(accepted, Err("WLT-1973".to_owned()));
    assert_eq!(world.count("lending.loan"), 0);
}
