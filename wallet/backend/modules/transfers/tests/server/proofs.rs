// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One rule for each test: what the database holds after it, and what an outage leaves.

use kit_contract::Wire;
use serde_json::{Value, json};
use transfers::*;

use crate::engine::Answers;
use crate::requests::{asking, by, in_tx};
use crate::schedules::{answers, approved, at, cancel, daily, made, movements, run, runs};
use crate::schedules::{state_of, submits, told};
use crate::world::*;
use crate::{abroad, requests};

struct Stop;

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self
    }
}

// Verifies: TRF-003 (I).
#[tokio::test(flavor = "multi_thread")]
async fn an_outside_account_is_stored_as_the_reference_that_party_gave() {
    let world = World::new().await;
    let receiver = json!({"bankAccount": {"bankCode": "BANKA", "number": "100200301"}});
    world.add(1, json!({ "receiver": receiver })).await.unwrap();
    let stored = world.db.ask("SELECT external_ref FROM transfer.payee");
    let kept = world.around.state().accounts.get(&stored).cloned();
    assert_eq!(kept.unwrap().number, "100200301");
    // No column of the schema takes a full number in the place of the reference or the mask.
    for (reference, masked) in [("100200301", "•••• 0301"), (&*stored, "100200301")] {
        let copy = format!(
            "INSERT INTO transfer.payee (id, owner_party_id, kind, value_hash, external_ref, \
             bank_code, masked, saved) VALUES ('{}', '{ME}', 'bank_account', sha256('n'), \
             '{reference}', 'BANKA', '{masked}', true)",
            payee_id(77)
        );
        assert_ne!(world.as_module(&copy), "", "{reference} {masked}");
    }
    let columns = world.db.ask(
        "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'transfer' \
         AND column_name ~ '(phone|account_number|full_name|nickname|note)$'",
    );
    assert_eq!(columns, "0");
}

// Verifies: TRF-028 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_account_pays_only_where_its_owner_may_debit_it() {
    let world = World::new().await;
    let from = |n: u32, receiver: Value| {
        json!({"source": {"accountId": format!("lac_01m8qedc00e00800000000000{n}")},
            "receiver": receiver, "amount": birr(500).write(), "name": "Abeba Bekele"})
    };
    let bank = json!({"bankAccount": {"bankCode": "BANKA", "number": "100200301"}});
    let wallet = json!({"walletNumber": "100000000002"});
    let refused = world.prepare(1, from(2, wallet.clone())).await;
    assert_eq!(code(refused), "WLT-0004");
    assert_eq!(world.count("prepared"), 0);
    for (key, receiver) in [(2, wallet), (3, bank)] {
        world.prepare(key, from(1, receiver)).await.unwrap();
        let asked = world.around.state().asks.last().cloned().unwrap();
        assert_eq!(asked.movement_type, "account_transfer");
        assert_eq!(asked.source.kind, "account");
    }
    let stored =
        "SELECT string_agg(DISTINCT movement_type, ',') || count(*) FROM transfer.prepared";
    assert_eq!(world.db.ask(stored), "account_transfer2");
}

// Verifies: TRF-036 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_partner_out_of_reach_leaves_the_cancellation_open_until_it_answers() {
    let world = World::new().await;
    let (_, got) = abroad::sent(&world).await;
    let open = TransferRemittanceState::CancelRequested;
    world.around.state().partner_down = true;
    assert_eq!(abroad::cancel(&world, false, 2).await.unwrap(), open);
    // The read asks again, finds nobody, and says that it is still not known.
    let read = async |key: u32| {
        let mut context = world.context();
        let asked = by::<op::GetRemittance>(false, key);
        let body = json!({"movementId": abroad::SENT});
        let read = world
            .module
            .get_remittance(&mut context, &asked, request(body));
        read.await.unwrap().remittance.state
    };
    assert_eq!(read(3).await, open);
    // An answer about another transfer is no answer either.
    world.around.state().partner_down = false;
    let mut other = abroad::report(RemitStatus::Returned, got);
    other.movement_id = "mov_01m8qedc00e008000000000099".to_owned();
    world.around.state().partner = Some(other);
    assert_eq!(read(4).await, open);
    assert_eq!(world.count("remit_return"), 0);
    // It was collected before: the cancellation ends as refused and no money comes back.
    world.around.state().partner = Some(abroad::report(RemitStatus::PaidOut, got));
    assert_eq!(read(5).await, TransferRemittanceState::PaidOut);
    assert_eq!(
        abroad::cancel(&world, false, 6).await.unwrap_err(),
        "WLT-1812"
    );
    assert_eq!(world.count("remit_return"), 0);
}

// Verifies: TRF-046 (I).
#[tokio::test(flavor = "multi_thread")]
async fn each_run_carries_its_own_number_mandate_and_a_check_of_the_day() {
    let world = crate::schedules::world().await;
    made(&world, 1, daily()).await;
    for day in ["2026-12-01", "2026-12-02"] {
        at(&world, day, 400);
        run(&world).await;
    }
    let asks: Vec<_> = {
        let state = world.around.state();
        let mandate = state.engine_runs.mandates.keys().next().cloned().unwrap();
        let quotes = state.engine_runs.quotes.values();
        quotes
            .map(|(_, ask)| {
                assert_eq!(ask.mandate_id, mandate);
                assert_eq!(ask.amount, birr(10_000));
                ask.execution
            })
            .collect()
    };
    assert_eq!(asks.iter().sum::<u32>(), 3, "the runs 1 and 2: {asks:?}");
    let checks = world.count("name_check");
    // Older than its time, the check is made and stored again before anything is sent.
    world.owner(
        "ALTER TABLE transfer.name_check DISABLE TRIGGER USER; \
         UPDATE transfer.name_check SET checked_at = now() - interval '181 days'; \
         ALTER TABLE transfer.name_check ENABLE TRIGGER USER",
    );
    at(&world, "2026-12-03", 400);
    run(&world).await;
    assert_eq!(
        (world.count("name_check"), submits(&world)),
        (checks + 1, 3)
    );
    // A close name is no match: the run fails, and nothing more is sent.
    for person in &mut world.around.state().people {
        person.name = "Abeb Bekele".to_owned();
    }
    at(&world, "2026-12-04", 400);
    run(&world).await;
    assert!(runs(&world).ends_with("2026-12-04 failed name_changed"));
    assert_eq!(
        (state_of(&world).as_str(), submits(&world)),
        ("paused name_changed", 3)
    );
}

// Verifies: TRF-048 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_setting_says_how_many_failures_in_a_row_pause() {
    let world = crate::schedules::world().await;
    world.around.state().rules.pause_after = 2;
    made(&world, 1, daily()).await;
    let failures = || world.db.ask("SELECT failures FROM transfer.schedule");
    let days = [
        (Answers::Refuses, "1"),
        (Answers::Completes, "0"),
        (Answers::Refuses, "1"),
    ];
    for (day, (answer, count)) in (1..).zip(days) {
        answers(&world, answer);
        at(&world, &format!("2026-12-0{day}"), 400);
        run(&world).await;
        assert_eq!(
            (failures().as_str(), state_of(&world).as_str()),
            (count, "active -")
        );
    }
    assert_eq!(told(&world, "transfer.schedulePaused"), 0);
    at(&world, "2026-12-04", 400);
    run(&world).await;
    assert_eq!(state_of(&world), "paused failures");
    assert_eq!(told(&world, "transfer.schedulePaused"), 1);
}

// Verifies: TRF-050 (I).
#[tokio::test(flavor = "multi_thread")]
async fn pause_resume_and_cancel_decide_what_is_sent() {
    let world = crate::schedules::world().await;
    let id = made(&world, 1, daily()).await;
    let asked = json!({ "scheduleId": id });
    macro_rules! turn {
        ($method:ident, $op:ident, $number:expr) => {{
            let (mut context, module) = (world.context(), &world.module);
            let admitted = approved::<op::$op>($number, false);
            let done: Result<(), Stop> = context
                .transaction_boxed(kit_db::Cause::operation("transfer.Test"), |tx| {
                    let (asked, admitted) = (asked.clone(), &admitted);
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request(asked)).await;
                        done.map(drop).map_err(|_| Stop)
                    })
                })
                .await;
            assert!(done.is_ok());
        }};
    }
    let day = async |day: &str| {
        at(&world, day, 400);
        run(&world).await;
        movements(&world)
    };
    assert_eq!(day("2026-12-01").await, 1);
    turn!(pause_schedule, PauseSchedule, 2);
    assert_eq!(state_of(&world), "paused customer");
    assert_eq!(day("2026-12-02").await, 1);
    assert_eq!(day("2026-12-03").await, 1);
    turn!(resume_schedule, ResumeSchedule, 3);
    assert_eq!(state_of(&world), "active -");
    // The dates that passed are skipped, also the one of today.
    assert_eq!(day("2026-12-04").await, 2);
    assert_eq!(cancel(&world, &id, 4, false).await, "");
    assert_eq!(state_of(&world), "cancelled -");
    assert_eq!(day("2026-12-05").await, 2);
    assert_ne!(
        world.as_module("UPDATE transfer.schedule SET state = 'active'"),
        ""
    );
}

// Verifies: TRF-072 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_choice_who_finds_me_counts_at_the_next_look_up() {
    let world = crate::recalls::paid().await;
    // The other person has the phone number 8 and has paid me; somebody else has not.
    world.around.state().people.last_mut().unwrap().phones = vec![phone(8)];
    let seen = async |key: u32| code(world.resolve(key, json!({"phone": phone(8)})).await);
    let choose = async |key: u32, who: &str| {
        let body = json!({ "findableBy": format!("TRANSFER_FINDABLE_{who}") });
        in_tx!(world, set_findable, SetFindable, true, key, body).unwrap();
    };
    assert_eq!(seen(20).await, "");
    choose(21, "NOBODY").await;
    assert_eq!(seen(22).await, "WLT-1800");
    choose(23, "KNOWN").await;
    assert_eq!(seen(24).await, "", "we have paid each other");
    let forget = "ALTER TABLE transfer.payee DISABLE TRIGGER USER; \
        UPDATE transfer.payee SET payment_count = 0, state = 'new'; \
        ALTER TABLE transfer.payee ENABLE TRIGGER USER";
    world.owner(forget);
    assert_eq!(seen(25).await, "WLT-1800", "a stranger");
    choose(26, "EVERYONE").await;
    assert_eq!(seen(27).await, "");
}

// The unit is the function of the database that alone holds the rule.
// Verifies: TRF-065 (U).
#[tokio::test(flavor = "multi_thread")]
async fn one_reminder_a_day_and_three_in_all() {
    let world = requests::world().await;
    let id = requests::create(&world, 1, asking(2, 100)).await.unwrap();
    let remind = async |key: u32| {
        let body = json!({ "requestId": id });
        let done = in_tx!(world, remind_request, RemindRequest, false, key, body);
        done.err().unwrap_or_default()
    };
    let hours = |n: u32| {
        world.owner(&format!(
            "ALTER TABLE transfer.money_request DISABLE TRIGGER USER; \
             UPDATE transfer.money_request SET \
             last_reminder_at = last_reminder_at - interval '{n} hours'; \
             ALTER TABLE transfer.money_request ENABLE TRIGGER USER"
        ));
    };
    for (key, soon) in [(10, 11), (20, 21), (30, 31)] {
        assert_eq!(remind(key).await, "", "{key}");
        assert_eq!(remind(key).await, "", "a repeat of the same call");
        hours(23);
        assert_eq!(remind(soon).await, "WLT-1833", "{key}");
        hours(1);
    }
    assert_eq!(remind(40).await, "WLT-1833", "a fourth");
    let sent = "SELECT reminders_sent FROM transfer.money_request";
    assert_eq!(world.db.ask(sent), "3");
    assert_ne!(
        world.as_module("UPDATE transfer.money_request SET reminders_sent = 4"),
        ""
    );
}

// The unit is the function of the database that alone holds the rule.
// Verifies: TRF-041, TRF-043 (U).
#[tokio::test(flavor = "multi_thread")]
async fn dates_at_the_ends_of_months_and_around_closed_days() {
    let world = World::new().await;
    let ask = |what: &str| world.db.ask(&format!("SELECT {what}"));
    for (what, wanted) in [
        (
            "transfer.occurrence('monthly', '2027-01-31', 31, 2)",
            "2027-02-28",
        ),
        (
            "transfer.occurrence('monthly', '2028-01-31', 32, 2)",
            "2028-02-29",
        ),
        (
            "transfer.occurrence('monthly', '2027-01-15', 1, 1)",
            "2027-02-01",
        ),
        (
            "transfer.occurrence('yearly', '2028-02-29', NULL, 2)",
            "2029-02-28",
        ),
        (
            "transfer.occurrence('yearly', '2028-02-29', NULL, 5)",
            "2032-02-29",
        ),
        (
            "transfer.occurrence('once', '2027-01-15', NULL, 1)",
            "2027-01-15",
        ),
        (
            "transfer.occurrence('once', '2027-01-15', NULL, 2) IS NULL",
            "t",
        ),
        (
            "transfer.occurrence('daily', '2027-01-15', NULL, 0) IS NULL",
            "t",
        ),
        // Over the end of a month, in both directions; an open day stays.
        (
            "transfer.moved('2027-01-31', 'after', '{2027-01-31}')",
            "2027-02-01",
        ),
        (
            "transfer.moved('2027-02-01', 'before', '{2027-02-01,2027-01-31}')",
            "2027-01-30",
        ),
        (
            "transfer.moved('2027-01-31', 'same_day', '{2027-01-31}')",
            "2027-01-31",
        ),
        (
            "transfer.moved('2027-01-30', 'before', '{2027-01-31}')",
            "2027-01-30",
        ),
    ] {
        assert_eq!(ask(what), wanted, "{what}");
    }
}
