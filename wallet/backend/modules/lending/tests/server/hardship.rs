// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Help with a loan: two persons and the customer, a new schedule beside the old one, and no
//! penalty afterwards.

use jiff::civil::date;
use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use serde_json::{Value, json};

use crate::staff_stops::everywhere;
use crate::world::{World, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";
const HELP: &str = "01920000-0000-7000-8000-000000000001";

fn decision(step: &str, term: u32) -> Value {
    json!({"loanId": LOAN, "hardshipId": HELP, "step": format!("LENDING_HARDSHIP_STEP_{step}"),
        "optionCode": "longer_term", "term": term, "firstDueDate": "2027-04-15",
        "reasonCode": "checked"})
}

async fn staff(world: &World, request: Value) -> Result<Value, String> {
    let ask = Ask::new(operation("DecideHardship"), Caller::Staff).unwrap();
    let ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
    world.call_as(ask, "DecideHardship", request).await
}

async fn accept(world: &World, version: u32) -> Result<Value, String> {
    let ask = Ask::new(operation("AcceptHardshipOption"), Caller::Customer).unwrap();
    let request = json!({"loanId": LOAN, "hardshipId": HELP, "scheduleVersion": version});
    let ask = ask.showing(&[Approval::Approve]);
    world.call_as(ask, "AcceptHardshipOption", request).await
}

// Verifies: LND-090, LND-092, LND-110.
// Example: LND-092/a.
#[tokio::test]
async fn a_new_schedule_takes_two_persons_and_the_customer() {
    let world = World::staged("a request is open").await;
    world.by_the_owner(
        "UPDATE lending.loan SET principal = 814597, paid_out = 814597, outstanding = 814597, \
         accrued_to = '2027-03-15', state = 'overdue'",
    );
    world.outside.get().today = date(2027, 3, 15);
    world.by_the_owner("UPDATE lending.hardship SET answer_by = '2027-03-22'");
    world.outside.get().limit = Some(10_000_000);
    // Not the own case, not above the role, not more instalments than the product has.
    world.outside.get().related = Some(true);
    assert_eq!(
        staff(&world, decision("PROPOSE", 8)).await,
        Err("WLT-1966".to_owned())
    );
    world.outside.get().related = Some(false);
    world.outside.get().limit = Some(814_596);
    assert_eq!(
        staff(&world, decision("PROPOSE", 8)).await,
        Err("WLT-1967".to_owned())
    );
    world.outside.get().limit = Some(10_000_000);
    assert!(staff(&world, decision("PROPOSE", 0)).await.is_err());
    assert!(staff(&world, decision("PROPOSE", 500)).await.is_err());
    assert!(accept(&world, 2).await.is_err());
    staff(&world, decision("PROPOSE", 8)).await.unwrap();
    // Proposed is not approved; the proposer cannot approve.
    assert_eq!(accept(&world, 2).await, Err("WLT-1974".to_owned()));
    assert_eq!(
        staff(&world, decision("APPROVE", 8)).await,
        Err("WLT-1966".to_owned())
    );
    let other = "UPDATE lending.hardship SET state = 'agreed'";
    assert!(world.by_the_module(other).contains("no such step"));
    world.by_the_owner("UPDATE lending.hardship SET approved_by = 'stf_9'");
    assert_eq!(accept(&world, 3).await, Err("WLT-1974".to_owned()));
    accept(&world, 2).await.unwrap();
    let rows = "SELECT string_agg(((r->>'principal')::bigint + (r->>'interest')::bigint)::text, \
         ',' ORDER BY (r->>'n')::int) FROM lending.loan, jsonb_array_elements(schedule) AS r \
         WHERE r->>'due' > '2027-03-15'";
    assert_eq!(
        world.db.ask(rows),
        "111200,111200,111200,111200,111200,111200,111200,111730"
    );
    let stands = "SELECT state || ' ' || penalty_stopped::text FROM lending.loan";
    assert_eq!(world.db.ask(stands), "restructured true");
    let kept = "SELECT version || ' ' || jsonb_array_length(replaced) FROM lending.reschedule";
    assert_eq!(world.db.ask(kept), "2 2");
}

// Verifies: LND-090.
#[tokio::test]
async fn a_request_pauses_reminders_is_queued_and_lapses_without_an_answer() {
    let world = World::staged("a loan").await;
    let ask = || json!({"loanId": LOAN, "reasonCode": "illness"});
    world.call("RequestHardship", ask()).await.unwrap();
    assert_eq!(
        world.call("RequestHardship", ask()).await,
        Err("WLT-1968".to_owned())
    );
    let queued = "SELECT coalesce(review_reason, '-') FROM lending.loan";
    assert_eq!(world.db.ask(queued), "hardship");
    let schedule = "INSERT INTO lending.reschedule (loan_id, cause, rows) \
         SELECT id, 'hardship', schedule FROM lending.loan";
    assert!(world.by_the_module(schedule).contains("three agree"));
    world.outside.get().today = date(2026, 12, 9);
    world.module.tidy(&mut world.context()).await.unwrap();
    assert_eq!(world.db.ask("SELECT state FROM lending.hardship"), "lapsed");
    assert_eq!(world.db.ask(queued), "-");
}

// Verifies: LND-090, LND-092.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_any_step_of_help_and_the_repeat_have_one_effect() {
    let shape = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
        || (SELECT string_agg(state, ',') FROM lending.hardship) || ' ' \
        || (SELECT count(*) FROM lending.reschedule) || ' ' \
        || (SELECT state || version FROM lending.loan) || ' ' \
        || (SELECT count(*) FROM lending.kit_outbox)";
    let ask = || json!({"loanId": LOAN, "reasonCode": "illness"});
    everywhere("RequestHardship", "a loan", shape, ask).await;
    let refuse = || decision("REFUSE", 8);
    everywhere("DecideHardship", "a request is open", shape, refuse).await;
    let accept = || json!({"loanId": LOAN, "hardshipId": HELP, "scheduleVersion": 2});
    everywhere("AcceptHardshipOption", "an option approved", shape, accept).await;
}
