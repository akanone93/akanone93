// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fresh results, a history that cannot be read and the complete recalculation.

use kit_contract::testing::{Ask, Less, OTHER_PERSON, PERSON};
use kit_contract::{Caller, Operation};
use serde_json::{Value, json};

use crate::others::{entry, entry_id};
use crate::stops::mortal;
use crate::world::{World, person};

fn age(world: &World) {
    world.one(
        "ALTER TABLE insight.status DISABLE TRIGGER USER;
         UPDATE insight.status SET synced_to = synced_to - interval '1 hour';
         ALTER TABLE insight.status ENABLE TRIGGER USER",
    );
}

async fn spending(world: &World) -> Value {
    let request = json!({ "month": "2026-12-01" });
    world.ask("GetSpending", 1, request).await.unwrap()
}

fn total(answer: &Value) -> &str {
    let spending = &answer["currencies"][0]["spending"]["minorUnits"];
    spending.as_str().unwrap_or("0")
}

// Verifies: INS-070, INS-072.
#[tokio::test(flavor = "multi_thread")]
async fn an_opened_page_reads_older_data_and_shows_the_last_where_it_cannot() {
    let world = World::new().await;
    world.synced(vec![entry(1, 100, "2026-12-01")]).await;
    world.others.said().history.push(entry(2, 50, "2026-12-02"));
    // Fresh enough: nothing is read.
    assert_eq!(total(&spending(&world).await), "100");
    age(&world);
    world.others.said().history_silent = true;
    let last = spending(&world).await;
    assert_eq!(total(&last), "100");
    assert!(last["asOf"].is_string(), "{last}");
    world.others.said().history_silent = false;
    let new = spending(&world).await;
    assert_eq!(total(&new), "150");
    assert!(new["asOf"].as_str() > last["asOf"].as_str(), "{new}");
    // The job reads for those whose results are older, and nobody else.
    world.others.said().history.push(entry(3, 7, "2026-12-03"));
    let mut context = world.context();
    let passed = world.module.sync_due(&mut context, None, 10).await.unwrap();
    assert_eq!((passed.done, passed.left), (0, 0));
    age(&world);
    let passed = world.module.sync_due(&mut context, None, 10).await.unwrap();
    assert_eq!((passed.done, passed.left), (1, 0));
    assert_eq!(total(&spending(&world).await), "157");
    let passed = world
        .module
        .renew_all(&mut context, None, 10)
        .await
        .unwrap();
    assert_eq!(passed.left, 1, "the accounts are silent");
}

/// One corrected entry, one that is not, and a budget that is over.
async fn corrected() -> World {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    world
        .ask("SetBudget", 1, crate::budgets::budget("total", 100))
        .await
        .unwrap();
    world
        .synced(vec![entry(1, 60, "2026-12-02"), entry(2, 60, "2026-12-03")])
        .await;
    let correction = json!({ "entryId": entry_id(1), "category": "food.drinks", "etag": "1" });
    world.ask("SetCategory", 2, correction).await.unwrap();
    world
}

fn staff() -> Ask {
    let operation = Operation::find(insights::OPERATIONS, "Recalculate").unwrap();
    Ask::new(operation, Caller::Staff).unwrap()
}

fn of(party: &str) -> Value {
    json!({ "partyId": party })
}

fn kept(world: &World) {
    let entries = "SELECT string_agg(category || ':' || source, ',' ORDER BY entry_id)
        FROM insight.entry";
    assert_eq!(
        world.one(entries),
        "food.drinks:customer,other.uncategorised:default"
    );
    assert_eq!(world.one("SELECT count(*) FROM insight.budget"), "1");
    assert_eq!(world.events("budgetReached"), "2");
}

// Verifies: INS-070, INS-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_recalculation_keeps_what_the_customer_chose_also_twice_at_once() {
    let world = corrected().await;
    let ask = staff();
    let (a, b) = tokio::join!(
        world.call_as(&ask, "Recalculate", 3, of(PERSON)),
        world.call_as(&ask, "Recalculate", 4, of(PERSON)),
    );
    for done in [a, b] {
        assert_eq!(done.unwrap()["state"], "INSIGHT_STATE_BUILDING");
    }
    assert_eq!(world.state(PERSON), "building");
    assert_eq!(world.one("SELECT count(*) FROM insight.entry"), "1");
    // Nothing is shown from a part of the history.
    let request = json!({ "month": "2026-12-01" });
    let done = world.ask("GetSpending", 1, request).await;
    assert_eq!(done, Err("WLT-2351".to_owned()));
    let mut context = world.context();
    world.module.sync_due(&mut context, None, 10).await.unwrap();
    assert_eq!(world.state(PERSON), "ready");
    kept(&world);
    assert_eq!(total(&spending(&world).await), "120");
}

// Verifies: INS-001, INS-070.
#[tokio::test(flavor = "multi_thread")]
async fn a_recalculation_needs_the_right_and_the_consent_of_the_person() {
    let world = corrected().await;
    let without = staff().without(Less::Right);
    let done = world.call_as(&without, "Recalculate", 3, of(PERSON)).await;
    assert!(done.is_err(), "{done:?}");
    let none = world
        .call_as(&staff(), "Recalculate", 4, of(OTHER_PERSON))
        .await;
    assert!(none.is_err(), "{none:?}");
    world.others.said().consent = None;
    let silent = world.call_as(&staff(), "Recalculate", 5, of(PERSON)).await;
    assert_eq!(silent, Err("WLT-2350".to_owned()));
    let mut context = world.context();
    world
        .module
        .consent_ended(&mut context, person(), None)
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "off");
    assert_eq!(world.state(OTHER_PERSON), "none");
    let late = world.one("SELECT insight.rebuild('pty_01jv000000e00800000000000a', 0)");
    assert_eq!(late, "f");
}

// Verifies: INS-070.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_recalculation_that_stops_at_any_step_happens_once() {
    let mut died = 0;
    for step in 0.. {
        let world = corrected().await;
        let watched = mortal(&world, step);
        let first = tokio::spawn(async move {
            let ask = staff();
            let done = watched.call_as(&ask, "Recalculate", 9, of(PERSON));
            done.await.unwrap();
        });
        let lived = first.await.is_ok();
        let ask = staff();
        world
            .call_as(&ask, "Recalculate", 9, of(PERSON))
            .await
            .unwrap();
        let mut context = world.context();
        world.module.sync_due(&mut context, None, 10).await.unwrap();
        kept(&world);
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the recalculation has no boundary");
}

// Verifies: INS-040, INS-007.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_decision_that_stops_at_any_step_happens_once() {
    let mut died = 0;
    for step in 0.. {
        let world = World::new().await;
        world
            .synced(vec![
                entry(1, 99, "2026-10-03"),
                entry(2, 99, "2026-11-03"),
                entry(3, 99, "2026-12-03"),
            ])
            .await;
        let id = world.one("SELECT id FROM insight.recurring");
        let request = json!({ "recurringId": id, "decision": "INSIGHT_DECISION_CONFIRM" });
        let watched = mortal(&world, step);
        let body = request.clone();
        let first = tokio::spawn(async move {
            watched.ask("SetRecurring", 7, body).await.unwrap();
        });
        let lived = first.await.is_ok();
        let one = world.ask("SetRecurring", 7, request.clone()).await.unwrap();
        assert_eq!(world.ask("SetRecurring", 7, request).await, Ok(one));
        assert_eq!(
            world.one("SELECT string_agg(state, ',') FROM insight.recurring"),
            "confirmed",
            "step {step}"
        );
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the decision has no boundary");
}
