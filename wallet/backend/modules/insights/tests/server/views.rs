// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Views by month, the export and who may read them.

use insights::{Consented, Direction, Entry, EntryKind};
use kit_contract::Caller;
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::interface::caller;
use crate::others::{RECORD, entry, entry_id, yes};
use crate::world::{World, person};

fn bought(n: u32, amount: i64, day: &str) -> Entry {
    Entry {
        merchant_category: Some("5411".to_owned()),
        ..entry(n, amount, day)
    }
}

fn back(n: u32, of: u32, amount: i64, day: &str) -> Entry {
    Entry {
        direction: Direction::In,
        kind: EntryKind::Undo {
            original: entry_id(of),
        },
        ..entry(n, amount, day)
    }
}

async fn month(world: &World, month: &str) -> Value {
    let request = json!({ "month": month });
    world.ask("GetSpending", 1, request).await.unwrap()
}

/// The minor units of a money field; an amount of zero is not written.
fn minor(money: &Value) -> &str {
    money["minorUnits"].as_str().unwrap_or("0")
}

fn food(view: &Value) -> Value {
    let rows = view["currencies"][0]["categories"].as_array().unwrap();
    let found = rows.iter().find(|row| row["category"] == "food.groceries");
    found.cloned().unwrap_or(Value::Null)
}

// Verifies: INS-020, INS-021, INS-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_month_is_shown_by_currency_beside_the_average_of_three_full_months() {
    let world = World::new().await;
    let euro = Entry {
        amount: Money::new(Currency::parse("EUR").unwrap(), 7),
        ..bought(20, 0, "2026-12-03")
    };
    let salary = Entry {
        movement_type: "salary.credit".to_owned(),
        direction: Direction::In,
        ..entry(21, 5000, "2026-12-01")
    };
    world
        .synced(vec![
            bought(1, 100, "2026-09-01"),
            bought(2, 200, "2026-10-15"),
            bought(3, 330, "2026-11-30"),
            bought(4, 500, "2026-12-02"),
            euro,
            salary,
        ])
        .await;
    let now = month(&world, "2026-12-01").await;
    assert_eq!(now.get("comparableFrom"), None);
    let currencies = now["currencies"].as_array().unwrap();
    assert_eq!(currencies.len(), 2, "one set for each currency");
    let xaf = &currencies[1];
    assert_eq!(xaf["spending"]["currencyCode"], "XAF");
    assert_eq!(
        (minor(&xaf["spending"]), minor(&xaf["income"])),
        ("500", "5000")
    );
    assert_eq!(minor(&xaf["averageSpending"]), "210");
    assert_eq!(minor(&currencies[0]["spending"]), "7");
    let rows = xaf["categories"].as_array().unwrap();
    let names: Vec<&str> = rows
        .iter()
        .map(|r| r["category"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"food") && names.contains(&"food.groceries"),
        "{names:?}"
    );
    // One receiver, once for money out and once for money in.
    assert_eq!(xaf["receivers"].as_array().unwrap().len(), 2);
    // November has only September and October whole before it.
    let before = month(&world, "2026-11-01").await;
    assert_eq!(before["comparableFrom"], "2026-12-01");
    assert_eq!(before["currencies"][0].get("averageSpending"), None);
    let overview = world.ask("GetOverview", 2, json!({})).await.unwrap();
    assert_eq!(overview["state"], "INSIGHT_STATE_READY");
    assert_eq!(overview["totals"].as_array().unwrap().len(), 2);
    let page = world
        .ask("GetSpending", 3, json!({ "pageSize": 1 }))
        .await
        .unwrap();
    let next = page["nextPageToken"].clone();
    let second = world
        .ask(
            "GetSpending",
            4,
            json!({ "pageSize": 10, "pageToken": next }),
        )
        .await
        .unwrap();
    assert_eq!(page["entries"].as_array().unwrap().len(), 1);
    assert_eq!(second["entries"].as_array().unwrap().len(), 2);
}

// Verifies: INS-011.
// Example: INS-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_reduces_the_month_of_the_purchase_and_is_no_income() {
    let world = World::new().await;
    // The refund arrives before the purchase that it takes back.
    let own = Entry {
        kind: EntryKind::OwnTransfer,
        ..entry(3, 900, "2026-06-05")
    };
    world
        .synced(vec![
            back(2, 1, 200, "2026-06-10"),
            bought(1, 200, "2026-05-20"),
            own,
            bought(4, 300, "2026-06-02"),
        ])
        .await;
    let may = month(&world, "2026-05-01").await;
    assert_eq!(minor(&may["currencies"][0]["spending"]), "0");
    let june = month(&world, "2026-06-01").await;
    assert_eq!(minor(&june["currencies"][0]["spending"]), "300");
    assert_eq!(minor(&june["currencies"][0]["income"]), "0");
    assert_eq!(minor(&food(&june)["amount"]), "300");
    // A reversal of the refund gives the purchase back.
    let reversal = Entry {
        direction: Direction::Out,
        ..back(5, 2, 200, "2026-06-11")
    };
    world.synced(vec![reversal]).await;
    let may = month(&world, "2026-05-01").await;
    assert_eq!(minor(&may["currencies"][0]["spending"]), "200");
}

// Verifies: INS-012.
#[tokio::test(flavor = "multi_thread")]
async fn a_divided_withdrawal_counts_by_its_parts() {
    let world = World::new().await;
    let cash = Entry {
        kind: EntryKind::CashWithdrawal,
        ..entry(1, 500, "2026-12-02")
    };
    world.synced(vec![cash]).await;
    let amount = |minor: &str| json!({ "currencyCode": "XAF", "minorUnits": minor });
    let parts = json!([{ "category": "food.groceries", "amount": amount("300") },
        { "category": "transport.taxi", "amount": amount("200") }]);
    let request = json!({ "entryId": entry_id(1), "etag": "1", "parts": parts });
    world.ask("SetCategory", 1, request).await.unwrap();
    world.synced(vec![back(2, 1, 350, "2026-12-03")]).await;
    let now = month(&world, "2026-12-01").await;
    assert_eq!(minor(&now["currencies"][0]["spending"]), "150");
    assert_eq!(minor(&food(&now)["amount"]), "0");
}

const READS: [&str; 4] = ["GetSpending", "Export", "ListBudgets", "GetOverview"];

fn request(name: &str) -> Value {
    match name {
        "Export" => json!({ "position": 0 }),
        _ => json!({}),
    }
}

// Verifies: INS-001, INS-002.
// Example: INS-001/a.
#[tokio::test(flavor = "multi_thread")]
async fn without_consent_only_the_explanation_is_answered_and_nothing_is_stored() {
    let world = World::new().await;
    let amount = json!({ "currencyCode": "XAF", "minorUnits": "10" });
    let changes = [
        (
            "SetCategory",
            json!({ "entryId": entry_id(1), "category": "food.drinks", "etag": "1" }),
        ),
        (
            "SetBudget",
            json!({ "amount": amount, "period": "INSIGHT_PERIOD_MONTH" }),
        ),
        (
            "DeleteBudget",
            json!({ "budgetId": entry_id(1), "etag": "1" }),
        ),
    ];
    for consent in [Some(Consented::No), None, Some(Consented::Held)] {
        world.others.said().consent = consent;
        for name in &READS[..3] {
            let done = world.ask(name, 1, request(name)).await;
            assert_eq!(done, Err("WLT-2350".to_owned()), "{name}");
        }
        for (name, body) in &changes {
            let done = world.ask(name, 2, body.clone()).await;
            assert_eq!(done, Err("WLT-2350".to_owned()), "{name}");
        }
        let told = world.ask("GetOverview", 3, json!({})).await.unwrap();
        assert_eq!(told["state"], "INSIGHT_STATE_OFF");
        assert_eq!(told["consentPurpose"], "insights");
        let examples = told["examples"].as_array().unwrap();
        assert!(!examples.is_empty() && examples.iter().all(|e| e["example"] == true));
    }
    let stored = "SELECT (SELECT count(*) FROM insight.status)
        + (SELECT count(*) FROM insight.entry) + (SELECT count(*) FROM insight.request)";
    assert_eq!(world.one(stored), "0");
}

// Verifies: INS-004, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_read_while_a_deletion_is_due_or_by_another_person() {
    let world = World::new().await;
    let mut context = world.context();
    let consent = world.module.consent_given(&mut context, person()).await;
    consent.unwrap();
    let cash = bought(1, 100, "2026-12-02");
    world.others.said().history.push(cash);
    // Still building: results are not shown.
    let done = world.ask("GetSpending", 1, json!({})).await;
    assert_eq!(done, Err("WLT-2351".to_owned()));
    world.synced(Vec::new()).await;
    let file = world.ask("Export", 2, request("Export")).await.unwrap();
    assert_eq!(file["parts"], 1);
    // Another person reads with a consent of the own and sees nothing of the first.
    let mut other = world.context();
    world
        .module
        .consent_given(&mut other, crate::world::other())
        .await
        .unwrap();
    let theirs = caller("ListBudgets", Caller::Customer).another();
    let none = world
        .call_as(&theirs, "ListBudgets", 3, json!({}))
        .await
        .unwrap();
    assert_eq!(none.get("budgets"), None);
    // The consent has ended but the deletion has not run.
    world.one(
        "ALTER TABLE insight.status DISABLE TRIGGER USER;
         UPDATE insight.status SET state = 'erasing', consent_no = consent_no + 1,
             cursor = NULL, synced_to = NULL, erase_due_at = now() + interval '1 day';
         ALTER TABLE insight.status ENABLE TRIGGER USER",
    );
    world.others.said().consent = Some(yes(RECORD));
    for name in &READS[..3] {
        let done = world.ask(name, 4, request(name)).await;
        assert_eq!(done, Err("WLT-2350".to_owned()), "{name}");
    }
    // Also the database shows nothing of an ended consent in sums.
    let counted = "SELECT count(*) FROM insight.counted(
        'pty_01jv000000e00800000000000a', '2026-01-01', '2026-12-31')";
    assert_eq!(world.one(counted), "0");
}
