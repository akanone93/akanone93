// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Budgets: what is refused, when a person is warned and what is carried over.

use insights::{Entry, InsightModule, Settings};
use kit_contract::Caller;
use kit_ids::Instant;
use kit_money::Currency;
use serde_json::{Value, json};

use crate::interface::caller;
use crate::others::{entry, entry_id, rules};
use crate::world::World;

pub(crate) fn budget(category: &str, amount: i64) -> Value {
    json!({ "category": category, "period": "INSIGHT_PERIOD_MONTH",
        "amount": { "currencyCode": "XAF", "minorUnits": amount.to_string() } })
}

fn food(n: u32, amount: i64) -> Entry {
    Entry {
        merchant_category: Some("5411".to_owned()),
        ..entry(n, amount, "2026-12-15")
    }
}

/// The warnings by their thresholds.
fn warnings(world: &World) -> String {
    world.events("budgetReached")
}

async fn spent(world: &World) -> Value {
    let all = world.ask("ListBudgets", 1, json!({})).await.unwrap();
    all["budgets"][0].clone()
}

// Verifies: INS-031, INS-033.
// Example: INS-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn each_threshold_warns_once_also_when_entries_arrive_together() {
    let world = World::new().await;
    world.synced(vec![food(1, 750)]).await;
    world
        .ask("SetBudget", 1, budget("food", 1000))
        .await
        .unwrap();
    assert_eq!(warnings(&world), "0");
    world
        .others
        .said()
        .history
        .extend([food(2, 150), food(3, 150)]);
    // Two calculations of the same entries at once.
    let (mut a, mut b) = (world.context(), world.context());
    let person = crate::world::person();
    let (a, b) = tokio::join!(
        world.module.sync(&mut a, person, 5),
        world.module.sync(&mut b, person, 5),
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(warnings(&world), "2");
    // A correction moves spending out and back: the figures change, no second warning.
    let set = |category: &str, version: &str| json!({ "entryId": entry_id(1), "category": category, "etag": version });
    world
        .ask("SetCategory", 2, set("shopping.general", "1"))
        .await
        .unwrap();
    assert_eq!(spent(&world).await["spent"]["minorUnits"], "300");
    world
        .ask("SetCategory", 3, set("food.groceries", "2"))
        .await
        .unwrap();
    assert_eq!(spent(&world).await["spent"]["minorUnits"], "1050");
    assert_eq!(warnings(&world), "2");
    let said = world
        .as_module("UPDATE insight.budget_period SET alerted_80 = false")
        .unwrap_err();
    assert!(said.contains("an alert that was sent stays sent"), "{said}");
}

// Verifies: INS-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_active_budget_for_the_same_time_is_refused() {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    let conflict = Err("WLT-2352".to_owned());
    let (a, b) = tokio::join!(
        world.ask("SetBudget", 1, budget("food", 1000)),
        world.ask("SetBudget", 2, budget("food", 2000)),
    );
    let mut said = [a.map(|_| ()), b.map(|_| ())];
    said.sort();
    assert_eq!(said, [Ok(()), Err("WLT-2352".to_owned())]);
    let own = json!({ "category": "food", "period": "INSIGHT_PERIOD_CUSTOM",
        "fromDate": "2026-12-20", "toDate": "2027-01-05",
        "amount": { "currencyCode": "XAF", "minorUnits": "5" } });
    assert_eq!(
        world.ask("SetBudget", 3, own).await.map(|_| ()),
        conflict.clone()
    );
    // Another category, the total and a paused one stand beside it.
    world
        .ask("SetBudget", 4, budget("food.drinks", 100))
        .await
        .unwrap();
    let mut total = budget("food", 100);
    total.as_object_mut().unwrap().remove("category");
    world.ask("SetBudget", 5, total).await.unwrap();
    let mut paused = budget("food", 100);
    paused["paused"] = json!(true);
    let paused = world.ask("SetBudget", 6, paused).await.unwrap();
    // Resumed, it meets the active one.
    let mut resumed = budget("food", 100);
    resumed["budgetId"] = paused["budget"]["id"].clone();
    resumed["etag"] = json!("1");
    assert_eq!(
        world.ask("SetBudget", 7, resumed).await.map(|_| ()),
        conflict
    );
    for wrong in [
        budget("income", 5),
        budget("income.salary", 5),
        budget("food", 0),
    ] {
        assert!(world.ask("SetBudget", 8, wrong).await.is_err());
    }
    let said = world
        .as_module(
            "SELECT insight.hold('pty_01jv000000e00800000000000a', 0);
             INSERT INTO insight.budget (party_id, consent_no, category, currency, amount,
                period, start_day, carry_over, state, created_on)
             VALUES ('pty_01jv000000e00800000000000a', 0, 'food', 'XAF', 5, 'month', 1, false,
                'active', '2026-12-01')",
        )
        .unwrap_err();
    assert!(
        said.contains("a budget for this category and time is active"),
        "{said}"
    );
}

// Verifies: INS-030, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn budgets_at_once_stop_at_the_largest_number_and_are_the_persons_own() {
    let world = World::new().await;
    let mut settings = Settings::new(Currency::parse("XAF").unwrap());
    settings.rules = rules();
    settings.max_budgets = 2;
    let module = InsightModule::new(
        world.clock.clone(),
        settings,
        world.others.clone(),
        &[7; 32],
    );
    let mut small = world.clone();
    small.module = module.unwrap();
    small.synced(Vec::new()).await;
    let (a, b, c) = tokio::join!(
        small.ask("SetBudget", 1, budget("food", 1)),
        small.ask("SetBudget", 2, budget("transport", 1)),
        small.ask("SetBudget", 3, budget("health", 1)),
    );
    let made: Vec<Value> = [a, b, c].into_iter().filter_map(Result::ok).collect();
    assert_eq!(made.len(), 2);
    let id = made[0]["budget"]["id"].clone();
    let delete = json!({ "budgetId": id, "etag": "1" });
    let theirs = caller("DeleteBudget", Caller::Customer).another();
    let mut context = small.context();
    let other = crate::world::other();
    small
        .module
        .consent_given(&mut context, other)
        .await
        .unwrap();
    let done = small
        .call_as(&theirs, "DeleteBudget", 4, delete.clone())
        .await;
    assert_eq!(done, Err("WLT-0004".to_owned()));
    let done = small.ask("DeleteBudget", 5, delete.clone()).await.unwrap();
    assert_eq!(done["budget"]["state"], "INSIGHT_BUDGET_STATE_ENDED");
    // The repeat of the key answers as before; a new key finds it ended.
    assert_eq!(
        small.ask("DeleteBudget", 5, delete.clone()).await.unwrap(),
        done
    );
    let again = small.ask("DeleteBudget", 6, delete).await;
    assert_eq!(again, Err("WLT-0006".to_owned()));
}

// Verifies: INS-032.
// Example: INS-032/a.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_of_a_month_is_carried_into_the_next() {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    let mut carried = budget("food", 1000);
    carried["carryOver"] = json!(true);
    world.ask("SetBudget", 1, carried).await.unwrap();
    world.synced(vec![food(1, 300)]).await;
    world
        .clock
        .set(Instant::parse("2027-01-02T09:00:00.000Z").unwrap());
    let now = spent(&world).await;
    assert_eq!(now["periodStart"], "2027-01-01");
    assert_eq!(now["limit"]["minorUnits"], "1700");
    assert_eq!(now["carried"]["minorUnits"], "700");
}
