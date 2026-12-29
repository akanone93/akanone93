// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Categories: their order, corrections, divisions and entries that come twice or late.

use insights::{Consented, Entry, EntryKind, EntryState, Sample, Synced};
use kit_contract::Caller;
use kit_contract::testing::{OTHER_PERSON, PERSON};
use serde_json::{Value, json};

use crate::interface::caller;
use crate::others::{RECORD, entry, entry_id, yes};
use crate::world::{World, person};

fn of(world: &World, n: u32, column: &str) -> String {
    world.one(&format!(
        "SELECT {column} FROM insight.entry WHERE entry_id = '{}'",
        entry_id(n)
    ))
}

fn withdrawal(n: u32, amount: i64) -> Entry {
    Entry {
        kind: EntryKind::CashWithdrawal,
        counterparty: None,
        ..entry(n, amount, "2026-12-03")
    }
}

fn parts(n: u32, version: &str, amounts: &[(&str, i64)]) -> Value {
    let parts: Vec<Value> = amounts
        .iter()
        .map(|(category, amount)| {
            json!({ "category": category,
                "amount": { "currencyCode": "XAF", "minorUnits": amount.to_string() } })
        })
        .collect();
    json!({ "entryId": entry_id(n), "etag": version, "parts": parts })
}

// Verifies: INS-010, INS-012, INS-016.
#[tokio::test(flavor = "multi_thread")]
async fn each_entry_gets_one_category_in_the_order_of_the_document() {
    let world = World::new().await;
    let with = |n: u32| entry(n, 100, "2026-12-02");
    let salary = Entry {
        movement_type: "salary.credit".to_owned(),
        direction: insights::Direction::In,
        merchant_category: Some("5411".to_owned()),
        ..with(1)
    };
    let merchant = Entry {
        merchant_category: Some("5411".to_owned()),
        biller_kind: Some("power".to_owned()),
        ..with(2)
    };
    let biller = Entry {
        biller_kind: Some("power".to_owned()),
        payee: Some("school".to_owned()),
        ..with(3)
    };
    let payee = Entry {
        payee: Some("school".to_owned()),
        label: Some("taxi".to_owned()),
        ..with(4)
    };
    // Income does not stand for money that goes out.
    let words = Entry {
        label: Some("Bonus, TAXI home".to_owned()),
        ..with(5)
    };
    let history = vec![
        salary,
        merchant,
        biller,
        payee,
        words,
        with(6),
        withdrawal(7, 500),
    ];
    world.synced(history).await;
    let wanted = [
        ("income.salary", "type"),
        ("food.groceries", "merchant_category"),
        ("utilities.electricity", "biller_kind"),
        ("education.school_fees", "payee"),
        ("transport.taxi", "words"),
        ("other.uncategorised", "default"),
        ("cash.withdrawal", "type"),
    ];
    for (n, (category, source)) in (1..).zip(wanted) {
        assert_eq!(
            of(&world, n, "category || ' ' || source"),
            format!("{category} {source}")
        );
    }
    assert_eq!(world.events("categoryAssigned"), "7");
    // No word of a label and no key of a receiver is stored.
    let kept = world.one("SELECT string_agg(e::text, ' ') FROM insight.entry AS e");
    assert!(!kept.contains("shop-1") && !kept.contains("TAXI"), "{kept}");
}

// Verifies: INS-017.
// Example: INS-017/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_entry_that_comes_twice_late_or_out_of_order_counts_once() {
    let world = World::new().await;
    let pending = Entry {
        state: EntryState::Pending,
        ..entry(1, 100, "2026-12-02")
    };
    let failed = Entry {
        state: EntryState::Failed,
        ..pending.clone()
    };
    let paid = entry(2, 300, "2026-12-02");
    world
        .synced(vec![pending.clone(), paid.clone(), paid.clone()])
        .await;
    world.synced(vec![failed, pending, paid]).await;
    assert_eq!(world.one("SELECT count(*) FROM insight.entry"), "2");
    assert_eq!(of(&world, 1, "state"), "3");
    let counted = world.one(
        "SELECT sum(amount) FROM insight.counted(
            'pty_01jv000000e00800000000000a', '2026-12-01', '2026-12-31')",
    );
    assert_eq!(counted, "300");
    assert_eq!(world.events("categoryAssigned"), "2");
}

// Verifies: INS-013.
// Example: INS-013/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_for_a_receiver_holds_for_past_and_future_entries() {
    let world = World::new().await;
    let shop = |n: u32| Entry {
        merchant_category: Some("5999".to_owned()),
        ..entry(n, 100, "2026-12-02")
    };
    let mut history: Vec<Entry> = (1..=12).map(shop).collect();
    history[0].state = EntryState::Pending;
    world.synced(history).await;
    let request = json!({ "entryId": entry_id(2), "category": "food.groceries",
        "allOfReceiver": true, "etag": "1" });
    let done = world.ask("SetCategory", 1, request.clone()).await.unwrap();
    assert_eq!(done["changed"], 12);
    // The same key again: the first answer, nothing twice.
    assert_eq!(world.ask("SetCategory", 1, request).await.unwrap(), done);
    assert_eq!(world.events("categoryAssigned"), "24");
    world
        .synced(vec![entry(1, 100, "2026-12-02"), shop(13)])
        .await;
    let chosen = world.one(
        "SELECT count(*) FROM insight.entry
         WHERE category = 'food.groceries' AND source = 'customer'",
    );
    assert_eq!(chosen, "13");
    // No later rule changes the choice, also not one written past the queries.
    let said = world
        .as_module("UPDATE insight.entry SET category = 'shopping.general', source = 'default'")
        .unwrap_err();
    assert!(said.contains("the choice of the customer stays"), "{said}");
}

// Verifies: INS-014, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_corrections_one_wins_and_nobody_corrects_for_another() {
    let world = World::new().await;
    world.synced(vec![entry(1, 100, "2026-12-02")]).await;
    let set = |category: &str| json!({ "entryId": entry_id(1), "category": category, "etag": "1" });
    let (a, b) = tokio::join!(
        world.ask("SetCategory", 1, set("food.drinks")),
        world.ask("SetCategory", 2, set("food.takeaway")),
    );
    let mut said = [a.map(|_| "ok".to_owned()), b.map(|_| "ok".to_owned())];
    said.sort();
    assert_eq!(said, [Ok("ok".to_owned()), Err("WLT-0006".to_owned())]);
    // Another person with a consent of the own does not see the entry.
    let mut context = world.context();
    let other = caller("SetCategory", Caller::Customer).another();
    world
        .module
        .consent_given(&mut context, crate::world::other())
        .await
        .unwrap();
    world.one(&format!(
        "ALTER TABLE insight.status DISABLE TRIGGER USER;
         UPDATE insight.status SET consent_record_id = '{RECORD}' WHERE party_id = '{OTHER_PERSON}';
         ALTER TABLE insight.status ENABLE TRIGGER USER"
    ));
    let done = world
        .call_as(&other, "SetCategory", 3, set("food.drinks"))
        .await;
    assert_eq!(done, Err("WLT-0004".to_owned()));
}

// Verifies: INS-012.
// Example: INS-012/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawal_is_divided_only_into_parts_that_give_its_amount() {
    let world = World::new().await;
    world
        .synced(vec![withdrawal(1, 500), entry(2, 500, "2026-12-03")])
        .await;
    let taxi = "transport.taxi";
    let food = "food.groceries";
    for wrong in [
        parts(1, "1", &[(food, 300), (taxi, 150)]),
        parts(1, "1", &[(food, 300), (taxi, 201)]),
        parts(1, "1", &[(food, 600), (taxi, -100)]),
        parts(1, "1", &[(food, i64::MAX), (taxi, i64::MAX)]),
        parts(2, "1", &[(food, 300), (taxi, 200)]),
    ] {
        let done = world.ask("SetCategory", 1, wrong).await;
        assert_eq!(done, Err("WLT-2353".to_owned()));
    }
    let as_food = json!({ "entryId": entry_id(1), "category": food, "etag": "1" });
    assert!(world.ask("SetCategory", 2, as_food).await.is_err());
    let good = parts(1, "1", &[(food, 300), (taxi, 200)]);
    let done = world.ask("SetCategory", 3, good).await.unwrap();
    assert_eq!(done["entry"]["parts"].as_array().unwrap().len(), 2);
    assert_eq!(done["entry"]["category"], "cash.withdrawal");
    // The database refuses parts that do not add up, whoever writes them.
    let said = world
        .as_module("UPDATE insight.part SET amount = 299 WHERE position = 1")
        .unwrap_err();
    assert!(
        said.contains("the parts do not give the withdrawal"),
        "{said}"
    );
    let said = world
        .as_module("UPDATE insight.entry SET category = 'income.salary' WHERE kind = 'plain'")
        .unwrap_err();
    assert!(said.contains("income_comes_in"), "{said}");
}

// Verifies: INS-015.
#[tokio::test(flavor = "multi_thread")]
async fn rules_below_the_quality_of_the_test_set_do_not_enter() {
    let world = World::new().await;
    let mut context = world.context();
    let sample = |amount: i64, category: &str| Sample {
        entry: entry(1, amount, "2026-12-01"),
        category: category.to_owned(),
    };
    let right = "other.uncategorised";
    let wrong = "food.drinks";
    for (part, rest, passes) in [(899, 101, false), (900, 100, true)] {
        let set = [sample(part, right), sample(rest, wrong)];
        let done = world.module.admit_rules(&mut context, &set).await;
        assert_eq!(done.is_ok(), passes, "{done:?}");
    }
    let done = world.module.admit_rules(&mut context, &[]).await;
    assert!(
        format!("{done:?}").contains("RULES_BELOW_QUALITY"),
        "{done:?}"
    );
    let said = world
        .as_module(
            "INSERT INTO insight.rule_version (version, digest, correct, total)
             VALUES (2, repeat('a', 64), 89, 100)",
        )
        .unwrap_err();
    assert!(said.contains("rules_quality"), "{said}");
}

// Verifies: INS-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_consent_that_ends_or_falls_silent_in_a_run_stops_the_writing() {
    let world = World::new().await;
    let mut context = world.context();
    world
        .others
        .said()
        .history
        .push(entry(1, 100, "2026-12-02"));
    // Yes when the step begins, silence after the history was read.
    world.others.said().consent_first = vec![Some(yes(RECORD)), None];
    let done = world.module.sync(&mut context, person(), 5).await.unwrap();
    assert_eq!(done, Synced::Stopped);
    assert_eq!(world.one("SELECT count(*) FROM insight.entry"), "0");
    // Withdrawn while the history was read, and the next step deletes.
    world.others.said().consent_first = vec![Some(yes(RECORD)), Some(Consented::No)];
    let done = world.module.sync(&mut context, person(), 5).await.unwrap();
    assert_eq!(done, Synced::Stopped);
    assert_eq!(world.one("SELECT count(*) FROM insight.entry"), "0");
    world.others.said().consent = Some(Consented::No);
    world.module.sync(&mut context, person(), 5).await.unwrap();
    assert_eq!(world.state(PERSON), "off");
}
