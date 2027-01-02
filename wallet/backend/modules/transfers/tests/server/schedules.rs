// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Schedules: created by an approval only, one movement for each due date, and every way of
//! paying one twice.

#![allow(
    clippy::indexing_slicing,
    clippy::assigning_clones,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approved, Caller, Channel, Declared, Principal, UuidText, Wire};
use kit_ids::ApprovalId;
use serde_json::{Value, json};
use transfers::*;

use crate::engine::Answers;
use crate::world::*;

/// An admitted call of this person with the approval of this number.
pub(crate) fn approved<O: Declared>(number: u32, another: bool) -> Admitted<O> {
    call_of(number, number, another)
}

/// The same with a key of its own.
#[allow(clippy::disallowed_methods, reason = "a test plays the request layer")]
fn call_of<O: Declared>(number: u32, key: u32, another: bool) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let ask = if another { ask.another() } else { ask };
    let base = ask.call().unwrap();
    let principal = base.principal();
    let given = principal.evidence().approval().map(|a| {
        let id = ApprovalId::parse(&format!("apr_01m8qedc00e00800000000{number:04}")).unwrap();
        Approved::proven(id, a.strength(), a.act().clone(), a.content().clone())
    });
    let session = principal.evidence().session().unwrap().clone();
    let person = Principal::person(
        principal.cell(),
        Channel::App,
        Caller::Customer,
        session,
        given,
    );
    let person = person.unwrap().on_device(principal.device().unwrap());
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    let call = kit_contract::Call::new(person, base.deadline()).with_key(key);
    Admitted::check(&call.with_features([O::OPERATION.feature])).unwrap()
}

pub(crate) fn terms(payee: u32, amount: i64, frequency: &str, start: &str) -> Value {
    json!({"source": {"walletId": wallet_id(1)}, "payeeId": payee_id(payee),
        "amount": birr(amount).write(), "frequency": frequency, "startDate": start,
        "nonBusinessDay": "TRANSFER_DAY_RULE_AFTER"})
}

fn monthly(start: &str) -> Value {
    terms(1, 10_000, "TRANSFER_FREQUENCY_MONTHLY", start)
}

pub(crate) fn daily() -> Value {
    terms(1, 10_000, "TRANSFER_FREQUENCY_DAILY", "2026-12-01")
}

/// A world with a saved payee of Bob.
pub(crate) async fn world() -> World {
    let world = World::new().await;
    world.payee(1, ME, 2, true);
    // The sender has checked the name before.
    let asked = json!({"receiver": {"payeeId": payee_id(1)}, "name": "Abeba Bekele"});
    world.check(900, asked).await.unwrap();
    world
}

pub(crate) async fn create(
    world: &World,
    number: u32,
    value: Value,
) -> Result<CreateScheduleResponse, kit_contract::Halt<TransferError>> {
    let mut context = world.context();
    let admitted = approved::<op::CreateSchedule>(number, false);
    world
        .module
        .create_schedule(&mut context, &admitted, request(value))
        .await
}

pub(crate) async fn made(world: &World, number: u32, value: Value) -> String {
    create(world, number, value)
        .await
        .unwrap()
        .schedule
        .id
        .to_string()
}

pub(crate) async fn run(world: &World) {
    let mut context = world.context();
    world.module.run_schedules(&mut context, 50).await.unwrap();
}

/// A job that found trouble: an answer that was lost.
pub(crate) async fn run_into_trouble(world: &World) {
    let mut context = world.context();
    assert!(world.module.run_schedules(&mut context, 50).await.is_err());
}

pub(crate) fn expire_claims(world: &World) {
    world.owner(
        "UPDATE transfer.schedule_run SET claimed_until = NULL \
         WHERE state IN ('due', 'submitted', 'waiting_retry')",
    );
}

pub(crate) fn at(world: &World, date: &str, minute: u32) {
    let mut state = world.around.state();
    state.today = date.to_owned();
    state.minute = minute;
}

pub(crate) fn answers(world: &World, answers: Answers) {
    world.around.state().engine_runs.answers = answers;
}

pub(crate) fn submits(world: &World) -> u32 {
    world.around.state().engine_runs.submits
}

pub(crate) fn movements(world: &World) -> usize {
    world.around.state().engine_runs.movements.len()
}

pub(crate) fn runs(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(due_date || ' ' || state || ' ' || coalesce(reason, '-'), \
         ', ' ORDER BY number), '') FROM transfer.schedule_run",
    )
}

pub(crate) fn state_of(world: &World) -> String {
    world.db.ask(
        "SELECT string_agg(state || ' ' || coalesce(pause_reason, '-'), ',') \
         FROM transfer.schedule",
    )
}

pub(crate) fn told(world: &World, event: &str) -> u32 {
    let strange = world.db.ask(
        "SELECT count(*) FROM transfer.kit_outbox AS o JOIN transfer.schedule AS s \
         ON s.id = o.subject WHERE o.data::jsonb->>'partyId' IS DISTINCT FROM s.party_id",
    );
    assert_eq!(strange, "0", "an event without the party of its schedule");
    let name = event.trim_start_matches("transfer.");
    let question =
        format!("SELECT count(*) FROM transfer.kit_outbox o WHERE o::text LIKE '%{name}%'");
    world.db.ask(&question).parse().unwrap()
}

pub(crate) async fn cancel(world: &World, id: &str, number: u32, another: bool) -> String {
    let mut context = world.context();
    let admitted = approved::<op::CancelSchedule>(number, another);
    code(
        world
            .module
            .cancel_schedule(
                &mut context,
                &admitted,
                request(json!({ "scheduleId": id })),
            )
            .await,
    )
}

pub(crate) async fn change(world: &World, number: u32, value: Value) -> String {
    let mut context = world.context();
    let admitted = approved::<op::ChangeSchedule>(number, false);
    code(
        world
            .module
            .change_schedule(&mut context, &admitted, request(value))
            .await,
    )
}

// Verifies: TRF-040, TRF-041, TRF-042, TRF-043.
// Example: TRF-042/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_schedule_is_made_once_by_one_approval_with_its_dates() {
    let world = world().await;
    let first = create(&world, 1, monthly("2027-01-31"))
        .await
        .unwrap()
        .schedule;
    let dates: Vec<String> = first
        .next_date
        .iter()
        .chain(&first.next_dates)
        .map(ToString::to_string)
        .collect();
    assert_eq!(dates, ["2027-01-31", "2027-02-28", "2027-03-31"]);
    // A repeat of the key answers the same schedule and tells nothing again.
    assert_eq!(
        made(&world, 1, monthly("2027-01-31")).await,
        first.id.to_string()
    );
    assert_eq!(told(&world, "transfer.scheduleCreated"), 1);
    assert_eq!(world.around.state().engine_runs.mandates.len(), 1);
    let mandate = world
        .around
        .state()
        .engine_runs
        .mandates
        .values()
        .next()
        .cloned()
        .unwrap();
    assert_eq!(mandate.0.destination.reference, wallet_id(2));
    assert_eq!(mandate.0.most, birr(10_000));

    let refused = [
        monthly("2026-11-30"),
        json!({"endDate": "2027-05-01", "count": 3}),
        json!({"endDate": "2026-12-31", "startDate": "2027-01-31"}),
        json!({"dayOfMonth": 33}),
        json!({"amountLimit": birr(9_999).write()}),
        json!({"payeeId": payee_id(9)}),
        json!({"source": {"walletId": wallet_id(2)}}),
    ];
    for (number, change) in refused.iter().enumerate() {
        let mut body = monthly("2027-01-31");
        for (name, value) in change.as_object().unwrap() {
            body[name] = value.clone();
        }
        let number = 10 + u32::try_from(number).unwrap();
        assert_ne!(code(create(&world, number, body).await), "", "{change}");
    }
    assert_eq!(world.count("schedule"), 1);

    // A closed day moves the run date and keeps the due date.
    world.around.state().closed = vec!["2027-01-31".to_owned(), "2027-02-01".to_owned()];
    let moved = create(&world, 2, monthly("2027-01-31"))
        .await
        .unwrap()
        .schedule;
    assert_eq!(moved.next_date.unwrap().to_string(), "2027-02-02");
}

// Verifies: TRF-040 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_used_approval_and_a_mandate_not_yet_active_start_nothing() {
    let world = world().await;
    world.around.state().engine_runs.waiting = true;
    made(&world, 1, daily()).await;
    // The same approval under another key.
    let mut body = daily();
    body["amount"] = birr(1).write();
    let mut context = world.context();
    let admitted_again = call_of::<op::CreateSchedule>(1, 2, false);
    let again = world
        .module
        .create_schedule(&mut context, &admitted_again, request(body))
        .await;
    assert_eq!(code(again), "WLT-1820");

    run(&world).await;
    assert_eq!((world.count("schedule_run"), submits(&world)), (0, 0));
    for mandate in world.around.state().engine_runs.mandates.values_mut() {
        mandate.1 = MandateStanding::Active;
    }
    run(&world).await;
    assert_eq!(
        (movements(&world), runs(&world)),
        (1, "2026-12-01 done -".to_owned())
    );

    // A mandate of somebody else is not taken.
    world.around.state().engine_runs.other_party = true;
    assert_ne!(code(create(&world, 3, daily()).await), "");
    run(&world).await;
    assert_eq!(movements(&world), 1);
}

// Verifies: TRF-044, TRF-045.
// Example: TRF-045/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn one_due_date_is_paid_once_whatever_stops_or_runs_beside() {
    let world = world().await;
    made(&world, 1, daily()).await;
    // Before the run time of the day nothing happens.
    at(&world, "2026-12-01", 359);
    run(&world).await;
    assert_eq!(world.count("schedule_run"), 0);
    // The quote is never answered, then the answer to the submission is lost.
    at(&world, "2026-12-01", 361);
    answers(&world, Answers::Silent);
    run_into_trouble(&world).await;
    assert_eq!(
        (submits(&world), runs(&world)),
        (0, "2026-12-01 submitted -".to_owned())
    );
    expire_claims(&world);
    answers(&world, Answers::Lost);
    run_into_trouble(&world).await;
    // While another task holds the run, nothing else touches it.
    answers(&world, Answers::Completes);
    run(&world).await;
    assert_eq!(
        (submits(&world), runs(&world)),
        (1, "2026-12-01 submitted -".to_owned())
    );
    expire_claims(&world);
    run(&world).await;
    assert_eq!((submits(&world), movements(&world)), (1, 1));
    assert_eq!(runs(&world), "2026-12-01 done -");

    // Two jobs at once, and a clock set back, pay each date once.
    at(&world, "2026-12-02", 700);
    let (mut one, mut two) = (world.context(), world.context());
    let (a, b) = tokio::join!(
        world.module.run_schedules(&mut one, 50),
        world.module.run_schedules(&mut two, 50)
    );
    a.unwrap();
    b.unwrap();
    at(&world, "2026-12-01", 700);
    run(&world).await;
    assert_eq!((submits(&world), movements(&world)), (2, 2));
    assert_eq!(runs(&world), "2026-12-01 done -, 2026-12-02 done -");
}

// Verifies: TRF-047, TRF-048.
// Example: TRF-047/a.
// Example: TRF-048/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn missing_funds_are_tried_at_the_times_and_three_failures_pause() {
    let world = world().await;
    made(&world, 1, daily()).await;
    answers(&world, Answers::Unfunded);
    at(&world, "2026-12-01", 360);
    run(&world).await;
    run(&world).await;
    assert_eq!(
        (submits(&world), runs(&world).as_str()),
        (1, "2026-12-01 waiting_retry no_funds")
    );
    at(&world, "2026-12-01", 719);
    run(&world).await;
    assert_eq!(submits(&world), 1);
    for minute in [720, 1080] {
        at(&world, "2026-12-01", minute);
        run(&world).await;
    }
    assert_eq!(
        (submits(&world), runs(&world).as_str()),
        (3, "2026-12-01 failed no_funds")
    );
    assert_eq!(told(&world, "transfer.scheduleFailed"), 1);
    assert_eq!(state_of(&world), "active -");

    // A completed run resets the count; then three in a row pause.
    answers(&world, Answers::Completes);
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!(world.db.ask("SELECT failures FROM transfer.schedule"), "0");
    answers(&world, Answers::Refuses);
    for day in ["2026-12-03", "2026-12-04", "2026-12-05"] {
        assert_eq!(state_of(&world), "active -");
        at(&world, day, 400);
        run(&world).await;
    }
    assert_eq!(state_of(&world), "paused failures");
    assert_eq!(told(&world, "transfer.schedulePaused"), 1);
    at(&world, "2026-12-06", 400);
    let sent = submits(&world);
    run(&world).await;
    assert_eq!(submits(&world), sent);
}

// Verifies: TRF-049, TRF-050.
// Example: TRF-050/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_pending_run_gets_no_other_attempt_and_a_cancel_says_it_was_sent() {
    let world = world().await;
    let id = made(&world, 1, daily()).await;
    answers(&world, Answers::Pending);
    at(&world, "2026-12-01", 400);
    run(&world).await;
    for (day, minute) in [("2026-12-01", 720), ("2026-12-01", 1080)] {
        at(&world, day, minute);
        run(&world).await;
    }
    assert_eq!(
        (submits(&world), runs(&world).as_str()),
        (1, "2026-12-01 submitted -")
    );
    // Somebody else does not reach it.
    assert_eq!(cancel(&world, &id, 8, true).await, "WLT-0004");
    assert_eq!(state_of(&world), "active -");
    assert_eq!(cancel(&world, &id, 9, false).await, "WLT-1821");
    assert_eq!(state_of(&world), "cancelled -");
    let ended = world
        .around
        .state()
        .engine_runs
        .mandates
        .values()
        .all(|m| m.1 == MandateStanding::Ended);
    assert!(ended);
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!((submits(&world), world.count("schedule_run")), (1, 1));
}

// Verifies: TRF-050 (F).
#[tokio::test(flavor = "multi_thread")]
async fn missed_and_paused_dates_are_not_made_up_and_an_end_finishes() {
    let world = world().await;
    let mut body = daily();
    body["count"] = json!(5);
    let id = made(&world, 1, body).await;
    // The job did not run for three days: only today is paid.
    at(&world, "2026-12-03", 400);
    run(&world).await;
    assert_eq!(
        runs(&world),
        "2026-12-01 skipped missed, 2026-12-02 skipped missed, 2026-12-03 done -"
    );
    assert_eq!(
        (submits(&world), told(&world, "transfer.scheduleFailed")),
        (1, 2)
    );

    let mut context = world.context();
    let pause = approved::<op::PauseSchedule>(2, false);
    let resume = approved::<op::ResumeSchedule>(3, false);
    let module = &world.module;
    let asked = json!({ "scheduleId": id });
    let done: Result<(), Stop> = context
        .transaction_boxed(kit_db::Cause::operation("transfer.PauseSchedule"), |tx| {
            let (asked, pause) = (asked.clone(), &pause);
            Box::pin(async move {
                let done = module.pause_schedule(tx, pause, request(asked)).await;
                done.map(drop).map_err(|_| Stop)
            })
        })
        .await;
    assert!(done.is_ok());
    at(&world, "2026-12-05", 400);
    run(&world).await;
    let done: Result<(), Stop> = context
        .transaction_boxed(kit_db::Cause::operation("transfer.ResumeSchedule"), |tx| {
            let (asked, resume) = (asked.clone(), &resume);
            Box::pin(async move {
                let done = module.resume_schedule(tx, resume, request(asked)).await;
                done.map(drop).map_err(|_| Stop)
            })
        })
        .await;
    assert!(done.is_ok());
    run(&world).await;
    assert_eq!(submits(&world), 1);
    at(&world, "2026-12-06", 400);
    run(&world).await;
    assert!(runs(&world).ends_with("2026-12-04 skipped paused, 2026-12-05 skipped paused"));
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (1, "finished -")
    );
}

// Verifies: TRF-040, TRF-046 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_raised_amount_needs_a_new_approval_and_a_changed_name_pauses() {
    let world = world().await;
    let id = made(&world, 1, daily()).await;
    let body = |etag: &str, amount: i64| json!({"scheduleId": id, "etag": etag, "amount": birr(amount).write()});
    assert_eq!(change(&world, 1, body("e1", 90_000)).await, "WLT-1820");
    assert_ne!(change(&world, 2, body("e0", 90_000)).await, "");
    assert_eq!(
        world.db.ask("SELECT amount FROM transfer.schedule"),
        "10000"
    );
    assert_eq!(change(&world, 3, body("e1", 90_000)).await, "");
    let mandates: Vec<_> = world
        .around
        .state()
        .engine_runs
        .mandates
        .values()
        .cloned()
        .collect();
    assert_eq!(mandates.len(), 2);
    assert_eq!(mandates[0].1, MandateStanding::Ended);
    assert_eq!(mandates[1].0.most, birr(90_000));
    at(&world, "2026-12-01", 400);
    run(&world).await;
    let sent = world
        .around
        .state()
        .engine_runs
        .quotes
        .values()
        .next()
        .cloned()
        .unwrap();
    assert_eq!(sent.1.amount, birr(90_000));

    // The payee is now somebody with another name: nothing is sent.
    for person in &mut world.around.state().people {
        person.name = "Somebody Else".to_owned();
    }
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (1, "paused name_changed")
    );
    assert_eq!(told(&world, "transfer.schedulePaused"), 1);
}

// Verifies: TRF-040, TRF-045, TRF-049 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_a_second_payment_and_unapproved_terms() {
    let world = world().await;
    made(&world, 1, daily()).await;
    answers(&world, Answers::Pending);
    at(&world, "2026-12-01", 400);
    run(&world).await;
    let attempts = [
        "UPDATE transfer.schedule SET amount = 20000",
        "UPDATE transfer.schedule SET amount = 20000, amount_limit = 20000",
        "UPDATE transfer.schedule SET payee_id = payee_id, target_ref = source_wallet_id",
        "UPDATE transfer.schedule SET next_number = 1",
        "UPDATE transfer.schedule SET frequency = 'weekly'",
        "UPDATE transfer.schedule_run SET state = 'due'",
        "UPDATE transfer.schedule_run SET attempt = 0",
        "UPDATE transfer.schedule_run SET amount = 1",
        "UPDATE transfer.schedule_run SET quote_id = NULL",
        "DELETE FROM transfer.schedule_run",
        "DELETE FROM transfer.schedule",
        "DELETE FROM transfer.schedule_approval",
        "INSERT INTO transfer.schedule_run (schedule_id, number, due_date, run_date, state) \
         SELECT id, 1, start_date, start_date, 'due' FROM transfer.schedule",
        "INSERT INTO transfer.schedule_run (schedule_id, number, due_date, run_date, state) \
         SELECT id, 2, start_date, start_date, 'due' FROM transfer.schedule",
        "INSERT INTO transfer.schedule_run (schedule_id, number, due_date, run_date, state) \
         SELECT id, 2, start_date + 1, start_date, 'submitted' FROM transfer.schedule",
    ];
    for statement in attempts {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
    assert_eq!(
        world.as_module("UPDATE transfer.schedule SET state = 'cancelled'"),
        ""
    );
    let back = "UPDATE transfer.schedule SET state = 'active'";
    assert_ne!(world.as_module(back), "", "{back}");
}

// Verifies: TRF-040 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_with_other_terms_than_the_schedule_starts_nothing() {
    let world = world().await;
    world.around.state().engine_runs.held_most = Some(birr(1_000_000));
    assert_eq!(code(create(&world, 1, daily()).await), "WLT-1820");
    run(&world).await;
    assert_eq!((world.count("schedule_run"), submits(&world)), (0, 0));
}

// Verifies: TRS-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_five_days_counts_no_failure_and_makes_no_day_up() {
    let world = world().await;
    made(&world, 1, daily()).await;
    answers(&world, Answers::Stopped);
    for day in 1..=5 {
        at(&world, &format!("2026-12-0{day}"), 400);
        run(&world).await;
    }
    assert_eq!(state_of(&world), "active -");
    assert_eq!(world.db.ask("SELECT failures FROM transfer.schedule"), "0");
    assert_eq!(told(&world, "transfer.scheduleFailed"), 5);
    assert_eq!(movements(&world), 0);

    answers(&world, Answers::Completes);
    at(&world, "2026-12-06", 400);
    run(&world).await;
    run(&world).await;
    assert_eq!((submits(&world), movements(&world)), (6, 1));
    let skipped: Vec<String> = (1..=5)
        .map(|day| format!("2026-12-0{day} failed stopped"))
        .collect();
    let all = format!("{}, 2026-12-06 done -", skipped.join(", "));
    assert_eq!(runs(&world), all);
}
