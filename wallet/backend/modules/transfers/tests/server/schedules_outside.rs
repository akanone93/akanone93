// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Schedules that pay a saved account at a bank.

#![allow(
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::Wire;
use serde_json::{Value, json};
use transfers::{MandateStanding, PartyData, RunAsk};

use crate::schedules::{
    at, change, create, made, run, run_into_trouble, runs, state_of, submits, terms, told,
};
use crate::world::*;

/// A world in which the account at this bank is saved with a checked name; its payee ID.
async fn saved(bank: &str, names: Names) -> (World, String) {
    let world = World::new().await;
    world.around.state().names = names;
    let receiver = json!({"bankAccount": {"bankCode": bank, "number": "100200301"}});
    let name = world.around.state().bank_name.clone();
    let asked = json!({ "receiver": receiver, "name": name });
    world.check(900, asked).await.unwrap();
    let id = world
        .db
        .ask("SELECT id FROM transfer.payee WHERE kind = 'bank_account'");
    (world, id)
}

fn daily(payee: &str, rule: &str) -> Value {
    let mut value = terms(1, 10_000, "TRANSFER_FREQUENCY_DAILY", "2026-12-01");
    value["payeeId"] = json!(payee);
    value["nonBusinessDay"] = json!(rule);
    value
}

fn asked(world: &World) -> Vec<RunAsk> {
    let state = world.around.state();
    let mut all: Vec<RunAsk> = state
        .engine_runs
        .quotes
        .values()
        .map(|q| q.1.clone())
        .collect();
    all.sort_by_key(|ask| ask.execution);
    all
}

const AFTER: &str = "TRANSFER_DAY_RULE_AFTER";
const SAME: &str = "TRANSFER_DAY_RULE_SAME_DAY";

// Verifies: TRF-040, TRF-046 (I).
#[tokio::test(flavor = "multi_thread")]
async fn every_run_goes_to_the_confirmed_account_by_the_way_of_its_bank() {
    for (bank, kind) in [("BANKA", "instant_out"), ("BANKB", "bank_transfer_out")] {
        for names in [Names::Compares, Names::Offers] {
            let (world, payee) = saved(bank, names).await;
            made(&world, 1, daily(&payee, AFTER)).await;
            let external = "SELECT external_ref FROM transfer.payee WHERE kind = 'bank_account'";
            let external = world.db.ask(external);
            let mandates = world.around.state().engine_runs.mandates.clone();
            let terms = &mandates.values().next().unwrap().0;
            assert_eq!(terms.destination.kind, "bank_account");
            assert_eq!(terms.destination.reference, external);
            for day in ["2026-12-01", "2026-12-02"] {
                at(&world, day, 400);
                run(&world).await;
            }
            let sent = asked(&world);
            assert_eq!(sent.len(), 2, "{bank}");
            for (ask, execution) in sent.iter().zip(1..) {
                assert_eq!(ask.movement_type, kind);
                assert_eq!(ask.destination, terms.destination);
                assert_eq!((ask.execution, ask.amount), (execution, birr(10_000)));
            }
            assert_eq!(
                (submits(&world), state_of(&world).as_str()),
                (2, "active -")
            );
        }
    }
}

// Verifies: TRF-046 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_name_account_or_mandate_sends_nothing_and_pauses() {
    let (world, payee) = saved("BANKA", Names::Compares).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    at(&world, "2026-12-01", 400);
    run(&world).await;
    assert_eq!(submits(&world), 1);
    // The check has aged and the bank now names somebody else.
    world.owner(
        "ALTER TABLE transfer.name_check DISABLE TRIGGER ALL; \
         UPDATE transfer.name_check SET checked_at = checked_at - interval '400 days'; \
         ALTER TABLE transfer.name_check ENABLE TRIGGER ALL",
    );
    world.around.state().bank_name = "Somebody Else".to_owned();
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (1, "paused name_changed")
    );
    assert_eq!(told(&world, "transfer.schedulePaused"), 1);

    let (world, payee) = saved("BANKA", Names::Offers).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    for mandate in world.around.state().engine_runs.mandates.values_mut() {
        mandate.1 = MandateStanding::Ended;
    }
    at(&world, "2026-12-01", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (0, "paused mandate_ended")
    );
    assert_eq!(asked(&world).len(), 0);

    // No network reaches the bank any more.
    let (world, payee) = saved("BANKB", Names::Offers).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    world.around.state().banks_gone = true;
    at(&world, "2026-12-01", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (0, "paused payee_not_usable")
    );

    // The account was reported after the schedule was made; while nobody knows, nothing goes.
    let (world, payee) = saved("BANKB", Names::Offers).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    world.around.state().reported = None;
    at(&world, "2026-12-01", 400);
    run_into_trouble(&world).await;
    assert_eq!(submits(&world), 0);
    assert!(!state_of(&world).starts_with("paused"));
    world.around.state().reported = Some(transfers::Reported::Confirmed);
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (0, "paused payee_not_usable")
    );

    // The law asks for data that the payer does not have.
    let (world, payee) = saved("BANKB", Names::Offers).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    let rule = PartyData::parse("any:any:payer.town+payee.name").unwrap();
    world.around.state().party_data = vec![rule];
    world.around.state().sender_lacks = vec!["payer.town".to_owned()];
    let refused = naming(create(&world, 2, daily(&payee, AFTER)).await);
    assert_eq!(refused.1, ["payer.town"]);
    at(&world, "2026-12-01", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (0, "paused data_missing")
    );

    // The vault answers with another account than was confirmed: nothing leaves.
    let (world, payee) = saved("BANKB", Names::Offers).await;
    made(&world, 1, daily(&payee, AFTER)).await;
    for account in world.around.state().accounts.values_mut() {
        account.number = "999999999".to_owned();
    }
    at(&world, "2026-12-01", 400);
    run_into_trouble(&world).await;
    assert_eq!((submits(&world), asked(&world).len()), (0, 0));
}

// Verifies: TRF-043 (U).
#[tokio::test(flavor = "multi_thread")]
async fn a_day_without_banks_is_kept_only_where_the_money_arrives_at_once() {
    let (world, payee) = saved("BANKB", Names::Offers).await;
    let refused = create(&world, 1, daily(&payee, SAME)).await;
    assert_eq!(code(refused), "WLT-1822");
    assert_eq!(world.count("schedule"), 0);

    let (world, payee) = saved("BANKA", Names::Offers).await;
    world.around.state().closed = vec!["2026-12-01".to_owned(), "2026-12-02".to_owned()];
    let id = made(&world, 1, daily(&payee, SAME)).await;
    at(&world, "2026-12-01", 400);
    run(&world).await;
    assert_eq!(asked(&world)[0].movement_type, "instant_out");
    // An amount above what the instant network takes needs the batch.
    let large = json!({"scheduleId": id, "etag": "e1", "amount": birr(1_000_001).write()});
    assert_eq!(change(&world, 2, large).await, "WLT-1822");
    // The customer has switched instant payments off: a closed day has no way left.
    world.instant(700, false).await;
    at(&world, "2026-12-02", 400);
    run(&world).await;
    assert_eq!(
        (submits(&world), state_of(&world).as_str()),
        (1, "paused not_instant")
    );
    assert!(runs(&world).ends_with("2026-12-02 failed not_instant"));
}

// Verifies: TRF-040, TRF-046 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_account_and_type_of_a_run() {
    let (world, payee) = saved("BANKB", Names::Offers).await;
    world.payee(1, ME, 2, true);
    made(&world, 1, daily(&payee, AFTER)).await;
    at(&world, "2026-12-01", 400);
    world.around.state().engine_runs.answers = crate::engine::Answers::Pending;
    run(&world).await;
    for statement in [
        "UPDATE transfer.schedule SET target_ref = 'xac_01m8qedc00e008000000000009'",
        "UPDATE transfer.schedule SET target_ref = source_wallet_id",
        "UPDATE transfer.schedule_run SET movement_type = 'instant_out'",
        "UPDATE transfer.schedule_run SET movement_type = 'p2p_transfer'",
        "UPDATE transfer.schedule_run SET target_ref = 'xac_01m8qedc00e008000000000009'",
        "INSERT INTO transfer.schedule_run (schedule_id, number, due_date, run_date, state, \
         movement_type) SELECT id, 2, start_date + 1, start_date + 1, 'due', \
         'instant_out' FROM transfer.schedule",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
}
