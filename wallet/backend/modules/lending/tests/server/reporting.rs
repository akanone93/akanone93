// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bureau records and disputes, a look on USSD, closing, and the load of the day-end.

use kit_contract::testing::Ask;
use kit_contract::{
    Approval, Assurance, Body, Call, Caller, Channel, Device, Hash, Principal, Session, UuidText,
};
use kit_ids::{CellId, DeviceId, Instant, PartyId, SessionId};
use serde_json::{Value, json};

use crate::fakes::PERSON;
use crate::suite::dispatch;
use crate::world::{Answer, World, app, code_of, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

async fn tidy(world: &World) {
    world.module.tidy(&mut world.context()).await.unwrap();
}

async fn dispute(world: &World, period: &str) -> Answer {
    let request = json!({"loanId": LOAN, "period": period, "reasonCode": "wrong_amount"});
    world.call("DisputeRecord", request).await
}

async fn decide(world: &World, correct: bool) -> Answer {
    let ask = Ask::new(operation("DecideDispute"), Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission, Approval::Reason]);
    let request = json!({"loanId": LOAN, "period": "2026-11", "correct": correct,
        "reasonCode": "checked"});
    world.call_as(ask, "DecideDispute", request).await
}

// Verifies: LND-130, LND-131.
#[tokio::test]
async fn a_record_goes_once_with_consent_and_a_dispute_is_decided_and_corrected() {
    let world = World::staged("a loan").await;
    world.by_the_owner("UPDATE lending.loan SET disbursed_on = '2026-11-15'");
    world.outside.get().consents.insert("bureau_request", false);
    tidy(&world).await;
    assert_eq!(world.count("lending.bureau_record"), 0);
    world.outside.get().consents.insert("bureau_request", true);
    tidy(&world).await;
    tidy(&world).await;
    let sent = world.outside.get().records.clone();
    assert_eq!(sent, [format!("{LOAN}/2026-11/1")]);
    let refused = dispute(&world, "2026-10").await;
    assert_eq!(refused, Err("WLT-1970".to_owned()));
    dispute(&world, "2026-11").await.unwrap();
    let again = dispute(&world, "2026-11").await;
    assert_eq!(again, Err("WLT-1970".to_owned()));
    // Past the time staff are alerted.
    world.by_the_owner("UPDATE lending.bureau_record SET due_at = now() - interval '1 day'");
    tidy(&world).await;
    let alerted = world
        .outside
        .get()
        .signals
        .iter()
        .any(|s| s.0 == "lending.disputeLate");
    assert!(alerted);
    world.outside.get().related = Some(true);
    assert_eq!(decide(&world, true).await, Err("WLT-1966".to_owned()));
    world.outside.get().related = Some(false);
    decide(&world, true).await.unwrap();
    assert_eq!(decide(&world, true).await, Err("WLT-1970".to_owned()));
    tidy(&world).await;
    let records = "SELECT string_agg(number || state, ',' ORDER BY number) \
         FROM lending.bureau_record";
    assert_eq!(world.db.ask(records), "1corrected,2sent");
    assert_eq!(world.outside.get().records.len(), 2);
    // The database takes no record for another party than the borrower.
    let wrong = format!(
        "INSERT INTO lending.bureau_record (loan_id, period, number, borrower, content, \
         content_hash) VALUES ('{LOAN}', '2026-12', 1, 'pty_01jv000000e00800000000000g', \
         '{{}}', '')"
    );
    assert!(world.by_the_module(&wrong).contains("no record"));
}

/// A call of the person of the samples over USSD.
#[expect(
    clippy::disallowed_methods,
    reason = "the test builder has no USSD channel; a test proves the session itself"
)]
async fn on_ussd(world: &World, name: &str, request: Value) -> Answer {
    let place = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let named = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
    let proof = Hash::parse(&"a".repeat(64)).unwrap();
    let session = Session::proven(named, PartyId::parse(PERSON).unwrap(), proof);
    let principal = Principal::person(place, Channel::Ussd, Caller::Customer, session, None);
    let deadline = Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-00000000abcd").unwrap();
    // The assurance that the gateway proves with the PIN.
    let phone = Device {
        id: DeviceId::parse("dev_01m8qedc00e008000000000001").unwrap(),
        assurance: Assurance::Al3,
    };
    let call = Call::new(principal.unwrap().on_device(phone), deadline)
        .with_features(["lending"])
        .with_key(key);
    let done = dispatch(world, &call, name, Body::new(request)).await;
    done.map(Body::into_value)
        .map_err(|halted| code_of(&halted))
}

// Verifies: LND-140.
// Example: LND-140/a.
#[tokio::test]
async fn a_look_on_ussd_counts_as_opened_and_makes_no_loan() {
    let world = World::staged("").await;
    world.offered(1, "false");
    world.outside.change_terms(|t| t.ussd_max_amount = 0);
    let asked = json!({"applicationId": app(1)});
    let off = on_ussd(&world, "OpenOffer", asked.clone()).await;
    assert_eq!(off, Err("WLT-1971".to_owned()));
    world.outside.change_terms(|t| t.ussd_max_amount = 100_000);
    on_ussd(&world, "OpenOffer", asked).await.unwrap();
    // The session ends before the PIN: nothing but the sheet in writing.
    tidy(&world).await;
    tidy(&world).await;
    assert_eq!(world.count("lending.loan"), 0);
    let sent = world.outside.get().delivered.clone();
    assert_eq!(sent, ["sheet-1", "sms:sheet-1"]);
    let opened = "SELECT count(*) FROM lending.offer WHERE opened_at IS NOT NULL";
    assert_eq!(world.db.ask(opened), "1");
}

// Verifies: LND-150.
#[tokio::test]
async fn a_loan_keeps_a_customer_and_closing_withdraws_open_applications() {
    use kit_contract::shared::closure::{
        CloseRequest, ClosureParticipant, ListObligationsRequest, op,
    };
    use kit_contract::{Wire, testing};
    let world = World::staged("a loan").await;
    world.seed_of(9, "second");
    let mut context = world.context();
    let request = ListObligationsRequest::accept(json!({"partyId": PERSON})).unwrap();
    let admitted = testing::admitted::<op::ListObligations>(Caller::System).unwrap();
    let found = world
        .module
        .list_obligations(&mut context, &admitted, request);
    let found = found.await.unwrap().write();
    assert_eq!(found["obligations"].as_array().map(Vec::len), Some(1));
    let request = json!({"partyId": PERSON, "closureId": "cas_01m8qedc00e008000000000001"});
    let admitted = testing::admitted::<op::Close>(Caller::System).unwrap();
    for _ in 0..2 {
        let request = CloseRequest::accept(request.clone()).unwrap();
        let done = world.module.close(&mut context, &admitted, request);
        done.await.unwrap();
    }
    assert_eq!(world.column(9, "state"), "withdrawn");
    assert_eq!(world.column(1, "state"), "accepted");
}

/// The load that is given: this many active loans.
const LOANS: u32 = 2_000;

// Measures LND-121 on the machine of the run; the requirement names the reference installation.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a load test: run by name with --ignored"]
#[expect(clippy::disallowed_methods, reason = "a measurement of time")]
async fn the_day_end_keeps_the_rate_of_a_million_loans_in_half_an_hour() {
    let world = World::staged("a loan").await;
    let many = format!("generate_series(1000, {}) AS n", LOANS + 999);
    let made = "'app_01m8qedc00e008' || lpad(n::text, 12, '0')";
    let who = "'pty_01m8qedc00e008' || lpad(n::text, 12, '0')";
    for (table, key, row) in [
        (
            "application",
            "id",
            format!("jsonb_build_object('id', {made}, 'borrower', {who}, 'party_id', {who})"),
        ),
        (
            "offer",
            "application_id",
            format!("jsonb_build_object('application_id', {made})"),
        ),
        (
            "loan",
            "application_id",
            format!(
                "jsonb_build_object('application_id', {made}, 'borrower', {who}, 'party_id', {who}, \
                 'id', 'lon_01m8qedc00e008' || lpad(n::text, 12, '0'), \
                 'movement_id', 'mov_01m8qedc00e008' || lpad(n::text, 12, '0'))"
            ),
        ),
    ] {
        world.by_the_owner(&format!(
            "INSERT INTO lending.{table} SELECT (jsonb_populate_record(t, {row})).* \
             FROM lending.{table} AS t, {many} \
             WHERE (to_jsonb(t)->>'{key}') = '{}'",
            app(1)
        ));
    }
    // What the server does by itself after so many new rows.
    world.by_the_owner("ANALYZE");
    // A day without due dates, and the day on which every loan is due.
    let mut times = Vec::new();
    for day in ["2026-12-14", "2026-12-15", "2026-12-31"] {
        world.outside.get().today = day.parse().unwrap();
        let ask = Ask::new(operation("RunDayEnd"), Caller::System).unwrap();
        let started = std::time::Instant::now();
        let done = world.call_as(ask, "RunDayEnd", json!({"businessDate": day}));
        assert_eq!(done.await.unwrap()["loans"], LOANS + 1);
        times.push(started.elapsed());
    }
    // One loan of ten is due, late or changes on a day; the others only count interest.
    let took = (times[1] * 9 + times[2]) / 10;
    let limit = std::time::Duration::from_millis(u64::from(LOANS) * 1_800 / 1_000);
    assert!(
        took <= limit,
        "{took:?} of {limit:?} for {LOANS}: {times:?}"
    );
}
