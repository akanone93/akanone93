// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Direct debits of the payers of a collection: mandates, notice, one hand-over, and what
//! the database refuses.

use std::sync::Arc;

use business::{ConfirmedMandate, DebitOutcome};
use kit_contract::testing::{COMPANY, PERSON};
use kit_flow::Boundaries;
use kit_ids::{CalendarDate, MovementId, PartyId};
use kit_money::Currency;
use serde_json::json;

use crate::asking::refused;
use crate::debits_world::{
    approved, arrives, charge, charging, checked, day, mandate, row, run, three,
};
use crate::files::{Once, proven};
use crate::world::{World, id};

fn why(world: &World) -> String {
    world.one("SELECT coalesce(string_agg(why, ',' ORDER BY row_no), '') FROM business.debit")
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_charge_is_approved_as_a_file_and_each_line_leaves_once() {
    let (world, vault, network) = charging().await;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 0).await.unwrap();
    assert_eq!(
        world.file("number::text || ' ' || total_minor", &file),
        "3 600"
    );
    approved(&world, 10, &file).await;
    assert_eq!(network.said().announced.len(), 3);
    assert_eq!(network.said().collected.len(), 3);
    assert_eq!(vault.said().submits, 0, "a charge is never a payment");
    assert_eq!(world.lines(&file), "pending,pending,pending");
    // Nothing is known: it stays, and nothing leaves again.
    run(&world).await;
    assert_eq!(network.said().collected.len(), 3);
    let of = |row: u8| format!("{file}.{}", row + 1);
    let outcomes = [
        DebitOutcome::Settled(movement(2)),
        DebitOutcome::Rejected("AM04".to_owned()),
        DebitOutcome::Unknown,
    ];
    for (row, outcome) in (1_u8..).zip(outcomes) {
        network.said().outcomes.insert(of(row), outcome);
    }
    run(&world).await;
    assert_eq!(world.lines(&file), "completed,failed,pending");
    assert_eq!(world.file("state", &file), "executing");
    network
        .said()
        .outcomes
        .insert(of(3), DebitOutcome::Settled(movement(4)));
    run(&world).await;
    assert_eq!(world.file("state", &file), "finished");
    assert_eq!(network.said().collected.len(), 3);
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn no_line_goes_without_an_active_mandate_that_covers_it() {
    let (world, _, network) = charging().await;
    for (name, payer, max) in [
        ("M-a", "a", "1000"),
        ("M-b", "b", "50"),
        ("M-c", "c", "9999"),
    ] {
        assert!(mandate(&world, name, payer, max).contains("OK"));
    }
    let gone = format!("SELECT business.end_mandate('{COMPANY}', 'M-c')");
    world.as_module(&gone).unwrap();
    // No mandate, one that is too small, one that ended, and that of another payer.
    let lines = [
        row(&world, "a", 100, 1, "M-x"),
        row(&world, "b", 100, 2, "M-b"),
        row(&world, "c", 100, 3, "M-c"),
        row(&world, "d", 100, 3, "M-a"),
    ];
    let file = checked(&world, 1, &lines.concat(), 0).await.unwrap();
    let codes = world.one(&format!(
        "SELECT string_agg(verdict || ':' || array_to_string(codes, '+'), ' ' ORDER BY row_no)
         FROM business.file_line WHERE file_id = '{file}'"
    ));
    let faulty = "faulty:mandate_invalid";
    assert_eq!(
        codes,
        format!("{faulty} {faulty} {faulty} {faulty}+not_in_collection")
    );
    assert_eq!(world.one("SELECT count(*) FROM business.debit"), "0");
    // More than the line of the collection owes, and a reference that is no line.
    let too_much = row(&world, "a", 501, 1, "M-a") + &row(&world, "a", 10, 9, "M-a");
    let other = checked(&world, 3, &too_much, 0).await.unwrap();
    let codes = world.one(&format!(
        "SELECT string_agg(array_to_string(codes, '+'), ' ' ORDER BY row_no)
         FROM business.file_line WHERE file_id = '{other}'"
    ));
    assert_eq!(codes, "not_in_collection not_in_collection");
    // Of another company there is no such mandate at all.
    let foreign = format!(
        "SELECT business.mandate_holds('{}', 'M-a', repeat('61', 32), 'XAF', 1,
             business.today() - 10, NULL)",
        id("biz", "b")
    );
    assert_eq!(world.one(&foreign), "f");
    let content = world.file("coalesce(content_hash, '')", &file);
    assert_eq!(content, "");
    assert_eq!(network.said().announced, Vec::<String>::new());
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_holds_the_mandate_also_against_the_role_of_the_module() {
    let (world, _, _) = charging().await;
    let file = world
        .does(
            "UploadFile",
            1,
            charge(&world, &row(&world, "a", 100, 1, "M-a"), 0),
        )
        .await
        .unwrap();
    let file = file["fileId"].as_str().unwrap().to_owned();
    // Past put_debit_lines: lines as of a payment file, which have no mandate.
    let line = json!([{ "row_no": 2, "target_id": id("xac", "a"), "target_hash": "61".repeat(32),
        "amount_minor": "100", "codes": [], "faulty": false }]);
    let put = format!("SELECT business.put_lines('{file}', '{line}', 'XAF', 7)");
    world.as_module(&put).unwrap();
    let price =
        format!("SELECT business.price_file('{file}', 100, business.debit_content('{file}'), 0)");
    world.as_module(&price).unwrap();
    let account = id("biz", "a");
    let send = format!(
        "SELECT business.submit_file('{account}', '{file}',
             business.debit_content('{file}'), NULL)"
    );
    let refusal = world.as_module(&send).unwrap_err();
    assert!(
        refusal.contains("WC003") && refusal.contains("needs its mandate"),
        "{refusal}"
    );
    for write in [
        "INSERT INTO business.mandate (account_id) VALUES ('x')",
        "UPDATE business.mandate SET ended_at = NULL",
        "DELETE FROM business.debit",
        "UPDATE business.debit SET announced_on = current_date",
        "UPDATE business.file_line SET state = 'sending'",
    ] {
        let refusal = world.as_module(write).unwrap_err();
        assert!(refusal.contains("permission denied"), "{write}: {refusal}");
    }
    // The payment path takes nothing of a charge.
    let container = format!("SELECT business.begin_send('{file}')");
    assert!(world.as_module(&container).unwrap().contains('f'));
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_was_not_announced_in_time_is_refused_and_none_is_early() {
    let (world, _, network) = charging().await;
    network.said().notice = 2;
    let lines = three(&world);
    let late = checked(&world, 1, &lines, 0).await.unwrap();
    approved(&world, 10, &late).await;
    assert_eq!(network.said().announced, Vec::<String>::new());
    assert_eq!(network.said().collected, Vec::<String>::new());
    assert_eq!(why(&world), "not_announced,not_announced,not_announced");
    assert_eq!(world.lines(&late), "refused,refused,refused");
    assert_eq!(world.file("state", &late), "finished");

    let (world, _, network) = charging().await;
    network.said().notice = 2;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 2).await.unwrap();
    approved(&world, 10, &file).await;
    run(&world).await;
    assert_eq!(network.said().announced.len(), 3, "told once, in time");
    assert_eq!(
        network.said().collected,
        Vec::<String>::new(),
        "never early"
    );
    assert_eq!(world.file("state", &file), "scheduled");
    for early in [
        format!("SELECT business.begin_debits('{file}')"),
        format!("SELECT business.begin_debit('{file}', 2, 2, 365, 30)"),
    ] {
        let said = world.as_module(&early).unwrap();
        assert!(said.contains('f') || said.contains("WAIT"), "{said}");
    }
    // Also a file that stands as executing sends nothing before its day.
    let state = |to: &str| {
        world.seed(&format!(
            "UPDATE business.file SET state = '{to}' WHERE id = '{file}';"
        ));
    };
    state("executing");
    let early = format!("SELECT business.begin_debit('{file}', 2, 2, 365, 30)");
    assert!(world.as_module(&early).unwrap().contains("WAIT"));
    state("scheduled");
    // A mandate that ends before the day holds nothing any more.
    let gone = format!("SELECT business.end_mandate('{COMPANY}', 'M-b')");
    world.as_module(&gone).unwrap();
    arrives(&world, &file, 2);
    run(&world).await;
    assert_eq!(world.lines(&file), "pending,refused,pending");
    assert_eq!(network.said().collected.len(), 2);
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn debits_that_are_off_or_not_answered_send_nothing() {
    let (world, _, network) = charging().await;
    let lines = three(&world);
    network.said().off = true;
    let sent = charge(&world, &lines, 0);
    refused(world.does("UploadFile", 1, sent.clone()).await, "WLT-0013");
    network.said().off = false;
    network.said().down = true;
    refused(world.does("UploadFile", 2, sent).await, "WLT-0013");
    network.said().down = false;
    let file = checked(&world, 3, &lines, 1).await.unwrap();
    network.said().off = true;
    let call = proven(PERSON, 9, "SubmitFile", &world.file("content_hash", &file));
    let request = kit_contract::Body::new(json!({ "fileId": file }));
    assert!(world.call(&call, "SubmitFile", request).await.is_err());
    network.said().off = false;
    approved(&world, 10, &file).await;
    assert_eq!(network.said().announced.len(), 3);
    // Switched off between the approval and the day, then nobody answers: nothing leaves.
    arrives(&world, &file, 1);
    network.said().off = true;
    run(&world).await;
    network.said().off = false;
    network.said().down = true;
    run(&world).await;
    assert_eq!(network.said().collected, Vec::<String>::new());
    assert_eq!(world.lines(&file), "not_sent,not_sent,not_sent");
    network.said().down = false;
    run(&world).await;
    assert_eq!(network.said().collected.len(), 3);
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_changed_after_the_approval_is_not_carried_out() {
    let (world, _, network) = charging().await;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 1).await.unwrap();
    approved(&world, 10, &file).await;
    arrives(&world, &file, 1);
    world.seed(&format!(
        "UPDATE business.file_line SET amount_minor = 101 WHERE file_id = '{file}'
         AND row_no = 2;"
    ));
    let begin = format!("SELECT business.begin_debits('{file}')");
    let refusal = world.as_module(&begin).unwrap_err();
    assert!(
        refusal.contains("WC003") && refusal.contains("what was approved"),
        "{refusal}"
    );
    let mut context = world.context();
    assert!(world.module.run_debits(&mut context).await.is_err());
    assert_eq!(network.said().collected, Vec::<String>::new());
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn two_workers_and_a_lost_answer_never_send_a_line_twice() {
    let (world, _, network) = charging().await;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 1).await.unwrap();
    approved(&world, 10, &file).await;
    arrives(&world, &file, 1);
    network.said().silent = true;
    tokio::join!(run(&world), run(&world));
    run(&world).await;
    let mut sent = network.said().collected.clone();
    sent.sort();
    sent.dedup();
    assert_eq!((sent.len(), network.said().collected.len()), (3, 3));
    assert_eq!(
        world.lines(&file),
        "sending,sending,sending",
        "unknown stays unknown"
    );
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_charge_that_stops_at_every_step_sends_each_line_at_most_once() {
    let (world, _, network) = charging().await;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 1).await.unwrap();
    approved(&world, 10, &file).await;
    arrives(&world, &file, 1);
    let stops = Arc::new(Once::default());
    let mut watched = world.clone();
    watched.module = world.module.clone().watched_by(Boundaries::watched(stops));
    let mut died = 0;
    loop {
        let one = watched.clone();
        #[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
        let task = tokio::spawn(async move { run(&one).await });
        if task.await.is_ok() {
            break;
        }
        died += 1;
        assert!(died < 40, "a step stops for ever");
    }
    assert!(died > 5);
    run(&world).await;
    let mut sent = network.said().collected.clone();
    let all = sent.len();
    sent.sort();
    sent.dedup();
    assert_eq!(sent.len(), all, "no line twice");
    // A line that was marked and not handed over stays unknown: it is never sent again.
    let states = world.lines(&file);
    assert!(
        states.split(',').all(|s| s == "pending" || s == "sending"),
        "{states}"
    );
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_that_the_payer_confirmed_counts_as_it_was_confirmed() {
    let (world, _, network) = charging().await;
    let organisation = PartyId::parse(COMPANY).unwrap();
    let mut confirmed = ConfirmedMandate {
        reference: "P-1".to_owned(),
        payer_hash: [b'a'; 32],
        currency: Currency::parse("XAF").unwrap(),
        signed_on: CalendarDate::parse(&day(&world, -10)).unwrap(),
        largest: Some(100),
    };
    let mut context = world.context();
    let module = &world.module;
    network.said().off = true;
    assert!(
        module
            .mandate_confirmed(&mut context, organisation, &confirmed)
            .await
            .is_err()
    );
    network.said().off = false;
    for _ in 0..2 {
        let done = module
            .mandate_confirmed(&mut context, organisation, &confirmed)
            .await;
        done.unwrap();
    }
    // Another content under the reference, and a signature older than the pack allows.
    confirmed.largest = None;
    assert!(
        module
            .mandate_confirmed(&mut context, organisation, &confirmed)
            .await
            .is_err()
    );
    confirmed.reference = "P-2".to_owned();
    confirmed.signed_on = CalendarDate::parse(&day(&world, -400)).unwrap();
    assert!(
        module
            .mandate_confirmed(&mut context, organisation, &confirmed)
            .await
            .is_err()
    );
    assert_eq!(
        world.one("SELECT string_agg(source, ',') FROM business.mandate"),
        "confirmed"
    );
    module
        .mandate_ended(&mut context, organisation, "P-1")
        .await
        .unwrap();
    let file = checked(&world, 1, &row(&world, "a", 100, 1, "P-1"), 0)
        .await
        .unwrap();
    assert_eq!(world.lines(&file), "not_sent");
    assert_eq!(world.one("SELECT count(*) FROM business.debit"), "0");
}

fn movement(end: u8) -> MovementId {
    MovementId::parse(&id("mov", &end.to_string())).unwrap()
}

/// A charge of the three lines whose debits are all on their way; the ID of the file.
async fn sent(world: &World) -> String {
    let lines = three(world);
    let file = checked(world, 1, &lines, 0).await.unwrap();
    approved(world, 10, &file).await;
    file
}

/// The mark of one debit of the file.
fn debit(world: &World, file: &str, row: u8, column: &str) -> String {
    world.one(&format!(
        "SELECT {column} FROM business.debit WHERE file_id = '{file}' AND row_no = {row}"
    ))
}

async fn reports(world: &World, file: &str, row: u8, outcome: DebitOutcome) {
    let mut context = world.context();
    let reference = format!("{file}.{row}");
    let done = world
        .module
        .debit_reported(&mut context, &reference, outcome);
    done.await.unwrap();
}

fn back(end: u8, units: i64) -> DebitOutcome {
    DebitOutcome::Returned {
        movement: movement(end),
        units,
        code: "MD06".to_owned(),
    }
}

/// The reserve of this debit is past its last day.
fn lapses(world: &World, file: &str, row: u8) {
    world.seed(&format!(
        "UPDATE business.debit SET reserve_until = business.today() - 1
         WHERE file_id = '{file}' AND row_no = {row};"
    ));
}

const PAID: &str = "SELECT string_agg(paid::text, ',' ORDER BY line) FROM business.line";

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn a_settled_debit_keeps_its_share_reserved_until_the_payer_cannot_take_it_back() {
    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    for row in [2_u8, 3, 4] {
        let settled = DebitOutcome::Settled(movement(row));
        network
            .said()
            .outcomes
            .insert(format!("{file}.{row}"), settled);
    }
    run(&world).await;
    run(&world).await;
    assert_eq!(world.file("state", &file), "finished");
    assert_eq!(world.one(PAID), "100,200,300");
    // A tenth, rounded up, from the day of the settlement; held once.
    let mark = "reserve_minor || ' ' || (reserve_until - business.today()) || ' ' || held";
    assert_eq!(debit(&world, &file, 3, mark), "20 30 true");
    assert_eq!(network.said().held.len(), 3);
    assert_eq!(network.said().released, Vec::<String>::new(), "not yet");
    for write in [
        "UPDATE business.debit SET reserve_minor = 0",
        "UPDATE business.debit SET released_at = now()",
        "UPDATE business.debit SET settled_on = current_date",
    ] {
        let refusal = world.as_module(write).unwrap_err();
        assert!(refusal.contains("permission denied"), "{write}: {refusal}");
    }
    let early = format!("SELECT business.debit_released('{file}', 2)");
    let refusal = world.as_module(&early).unwrap_err();
    assert!(
        refusal.contains("WC003") && refusal.contains("not yet free"),
        "{refusal}"
    );
    // A smaller reserve said a second time changes nothing.
    let again = format!(
        "SELECT business.debit_settled('{file}', 3, '{}', 0, 0)",
        movement(3)
    );
    assert!(world.as_module(&again).unwrap().contains("ALREADY"));
    assert_eq!(debit(&world, &file, 3, mark), "20 30 true");
    // Closing waits while a debit can still come back.
    let open = format!("SELECT business.open_items('{}')", id("biz", "a"));
    assert!(world.one(&open).contains("business.GetFile"));
    for row in [2, 3, 4] {
        lapses(&world, &file, row);
    }
    run(&world).await;
    assert_eq!(network.said().released.len(), 3);
    assert!(!world.one(&open).contains("business.GetFile"));
}

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn a_return_is_booked_once_against_the_reserve_and_then_the_account() {
    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    reports(&world, &file, 2, DebitOutcome::Settled(movement(2))).await;
    // Twice, also by two at once.
    tokio::join!(
        reports(&world, &file, 2, back(2, 100)),
        reports(&world, &file, 2, back(2, 100))
    );
    run(&world).await;
    run(&world).await;
    let booked = network.said().booked.clone();
    assert_eq!(booked, vec![(format!("{file}.2"), 100, 10)]);
    assert_eq!(world.one(PAID), "0,0,0", "the line is open again");
    let mark = "return_code || ' ' || booked || ' ' || debt_minor";
    assert_eq!(debit(&world, &file, 2, mark), "MD06 true 0");
    assert_eq!(network.said().released, vec![format!("{file}.2")]);
    // Before the settlement is known, and more than the debit, which the account cannot cover.
    network.said().covers = Some(50);
    reports(&world, &file, 3, back(3, 250)).await;
    run(&world).await;
    assert_eq!(
        debit(&world, &file, 3, "debt_minor || ' ' || reserve_minor"),
        "200 20"
    );
    assert_eq!(world.one(PAID), "0,0,0");
    // Staff are told of the debt and of what came back above the debit.
    let short = "SELECT concat_ws(' ', count(*), max(data::jsonb #>> '{debt,minorUnits}'),
        max(data::jsonb #>> '{excess,minorUnits}')) FROM business.kit_outbox
        WHERE kind = 'business.debitShort.v1'";
    assert_eq!(world.one(short), "1 200 50");
    // After the reserve was freed: the account alone.
    network.said().covers = None;
    reports(&world, &file, 4, DebitOutcome::Settled(movement(4))).await;
    lapses(&world, &file, 4);
    run(&world).await;
    reports(&world, &file, 4, back(4, 300)).await;
    run(&world).await;
    let last = network.said().booked.last().cloned().unwrap();
    assert_eq!(last, (format!("{file}.4"), 300, 0));
    // A debt keeps the company from closing.
    let open = format!("SELECT business.open_items('{}')", id("biz", "a"));
    assert!(world.one(&open).contains("business.GetFile"));
    let invented = format!("SELECT business.debit_booked('{file}', 2, 101)");
    assert!(world.as_module(&invented).unwrap().contains("ALREADY"));
}

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn money_of_a_debit_survives_a_stop_at_every_step() {
    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    network
        .said()
        .outcomes
        .insert(format!("{file}.2"), back(2, 100));
    let stops = Arc::new(Once::default());
    let mut watched = world.clone();
    watched.module = world.module.clone().watched_by(Boundaries::watched(stops));
    let mut died = 0;
    loop {
        let one = watched.clone();
        #[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
        let task = tokio::spawn(async move { run(&one).await });
        if task.await.is_ok() {
            break;
        }
        died += 1;
        assert!(died < 60, "a step stops for ever");
    }
    run(&world).await;
    run(&world).await;
    assert_eq!(
        debit(&world, &file, 2, "booked || ' ' || debt_minor"),
        "true 0"
    );
    assert_eq!(world.one("SELECT count(*) FROM business.payment"), "1");
    assert_eq!(world.one(PAID), "0,0,0");
    // Every attempt names the same reference and amounts.
    let mut booked = network.said().booked.clone();
    booked.dedup();
    assert_eq!(booked, vec![(format!("{file}.2"), 100, 10)]);
    assert_eq!(network.said().released.first(), Some(&format!("{file}.2")));
}

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn the_reserve_is_rounded_up() {
    let (world, _, _) = charging().await;
    assert!(mandate(&world, "M-a", "a", "1000").contains("OK"));
    let file = checked(&world, 1, &row(&world, "a", 101, 1, "M-a"), 0)
        .await
        .unwrap();
    approved(&world, 10, &file).await;
    reports(&world, &file, 2, DebitOutcome::Settled(movement(2))).await;
    assert_eq!(debit(&world, &file, 2, "reserve_minor"), "11");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_charge_sends_nothing_more_and_still_hears_what_left() {
    let (world, _, network) = charging().await;
    let lines = three(&world);
    let file = checked(&world, 1, &lines, 1).await.unwrap();
    approved(&world, 10, &file).await;
    arrives(&world, &file, 1);
    network.said().off = true;
    run(&world).await;
    network.said().off = false;
    let stop = json!({ "fileId": file });
    world.does("StopFile", 20, stop).await.unwrap();
    run(&world).await;
    assert_eq!(network.said().collected, Vec::<String>::new());
    assert_eq!(world.lines(&file), "cancelled,cancelled,cancelled");

    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    world.seed(&format!(
        "UPDATE business.file SET state = 'stopped' WHERE id = '{file}';"
    ));
    let settled = DebitOutcome::Settled(movement(2));
    network.said().outcomes.insert(format!("{file}.2"), settled);
    run(&world).await;
    assert_eq!(world.lines(&file), "completed,pending,pending");
}

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn money_that_comes_after_debits_were_switched_off_is_recorded_with_its_reserve() {
    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    network.said().off = true;
    let arrived = DebitOutcome::Settled(movement(2));
    network.said().outcomes.insert(format!("{file}.2"), arrived);
    run(&world).await;
    let mark = "reserve_minor || ' ' || (reserve_until - business.today()) || ' ' || held";
    assert_eq!(debit(&world, &file, 2, mark), "10 30 true");
    assert_eq!(world.one(PAID), "100,0,0");
}

// Verifies: BUS-085.
#[tokio::test(flavor = "multi_thread")]
async fn a_debit_with_an_impossible_report_holds_up_no_other_and_is_told() {
    let (world, _, network) = charging().await;
    let file = sent(&world).await;
    network
        .said()
        .outcomes
        .insert(format!("{file}.2"), back(2, 0));
    let arrived = DebitOutcome::Settled(movement(3));
    network.said().outcomes.insert(format!("{file}.3"), arrived);
    let mut context = world.context();
    assert!(world.module.run_debits(&mut context).await.is_err());
    assert_eq!(debit(&world, &file, 3, "held"), "t");
    // The damaged one is settled and watched again; the reserve of the other goes free.
    lapses(&world, &file, 3);
    assert!(world.module.run_debits(&mut context).await.is_err());
    assert_eq!(network.said().released, [format!("{file}.3")]);
}
