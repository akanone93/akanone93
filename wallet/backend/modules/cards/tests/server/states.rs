// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Replacement, renewal and the states of the processor.

use serde_json::{Value, json};

use crate::world::{DAY, Who, World, card};

fn replace(reason: &str) -> Value {
    json!({
        "cardId": card(1), "reason": format!("CARD_REPLACE_REASON_{reason}"), "newCard": true,
    })
}

fn report(card_ref: &str, position: u32, state: &str) -> Value {
    json!({
        "cardRef": card_ref, "position": position.to_string(),
        "state": format!("CARD_PROCESSOR_STATE_{state}"),
    })
}

fn field(world: &World, id: &str, name: &str) -> String {
    world.ask(&format!("SELECT {name} FROM cards.card WHERE id = '{id}'"))
}

// Verifies: CRD-026.
#[tokio::test(flavor = "multi_thread")]
async fn the_old_card_works_until_the_new_one_is_activated_with_its_controls() {
    let world = World::seeded().await;
    let narrow = json!({ "cardId": card(1), "online": false });
    world.me("SetControls", narrow).await.unwrap();
    let key = world.key();
    let done = world
        .send(Who::Me, key, "Replace", replace("DAMAGED"))
        .await
        .unwrap();
    let again = world
        .send(Who::Me, key, "Replace", replace("DAMAGED"))
        .await;
    assert_eq!(again, Ok(done.clone()));
    let new = done["newCard"]["id"].as_str().unwrap().to_owned();
    assert_eq!(world.decided("ref-1", "old", 100).await, "approve");
    let second = world.me("Replace", replace("DAMAGED")).await;
    assert_eq!(second.unwrap_err(), "WLT-1900");

    let card_ref = field(&world, &new, "processor_ref");
    let sent = report(&card_ref, 1, "SENT");
    world.processor("HandleStateChange", sent).await.unwrap();
    let activate = json!({ "cardId": new, "lastFour": "0001" });
    world.me("Activate", activate).await.unwrap();
    assert_eq!(world.state_of(1), "replaced");
    assert_eq!(world.decided("ref-1", "older", 100).await, "card_state");
    let carried = world.me("Get", json!({ "cardId": new })).await.unwrap();
    // A switch that is off is not written; one that is on is.
    assert!(carried["controls"]["online"].is_null());
    assert_eq!(carried["controls"]["contactless"], true);
    assert_eq!(world.events("replaced"), "1");
}

// Verifies: CRD-027.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_is_renewed_once_and_not_again_after_the_renewal_is_cancelled() {
    let world = World::seeded().await;
    world.by_the_owner(&format!(
        "UPDATE cards.card SET expiry_month = '2026-12' WHERE id = '{}';",
        card(1)
    ));
    let successors = format!(
        "SELECT count(*) FROM cards.card WHERE replaces_id = '{}'",
        card(1)
    );
    world.run_due().await;
    world.run_due().await;
    assert_eq!(world.ask(&successors), "1");
    assert_eq!(world.events("expiring"), "1");
    let new = world.ask(&format!(
        "SELECT id FROM cards.card WHERE replaces_id = '{}'",
        card(1)
    ));
    world.me("Cancel", json!({ "cardId": new })).await.unwrap();
    world.run_due().await;
    assert_eq!(world.ask(&successors), "1");
    assert_eq!(world.state_of(1), "active");
    world.after(DAY * 31);
    world.run_due().await;
    assert_eq!(world.state_of(1), "expired");
    assert_eq!(world.decided("ref-1", "late", 100).await, "card_state");
}

// Verifies: CRD-028.
#[tokio::test(flavor = "multi_thread")]
async fn states_follow_the_drawing_and_a_stale_version_changes_nothing() {
    let world = World::seeded().await;
    let stale = json!({ "cardId": card(1), "etag": "7" });
    let answer = world.by(Who::Session, "Freeze", stale).await;
    assert_eq!(answer.unwrap_err(), "WLT-0006");
    for (name, id) in [("Freeze", 3), ("Unfreeze", 1)] {
        let answer = world.me(name, json!({ "cardId": card(id) })).await;
        assert_eq!(answer.unwrap_err(), "WLT-1900", "{name}");
    }
    world
        .me("Cancel", json!({ "cardId": card(1) }))
        .await
        .unwrap();
    for name in ["Freeze", "Cancel"] {
        let answer = world.me(name, json!({ "cardId": card(1) })).await;
        assert_eq!(answer.unwrap_err(), "WLT-1900", "{name}");
    }
    for (id, state) in [(1, "active"), (2, "sent"), (3, "frozen"), (6, "active")] {
        let change = format!(
            "UPDATE cards.card SET state = '{state}', frozen_by = holder WHERE id = '{}'",
            card(id)
        );
        assert!(
            world.as_module(&change).unwrap_err().contains("WC003"),
            "{id} {state}"
        );
    }
}

// Verifies: CRD-029.
#[tokio::test(flavor = "multi_thread")]
async fn a_stricter_report_is_taken_over_and_a_looser_one_is_alerted() {
    let world = World::seeded().await;
    let say = |position, state| report("ref-1", position, state);
    world
        .processor("HandleStateChange", say(2, "BLOCKED"))
        .await
        .unwrap();
    assert_eq!(world.state_of(1), "blocked");
    assert_eq!(world.outside.get().alerts.len(), 0);
    for (position, state) in [(3, "ACTIVE"), (4, "FROZEN")] {
        world
            .processor("HandleStateChange", say(position, state))
            .await
            .unwrap();
        assert_eq!(world.state_of(1), "blocked", "{state}");
    }
    assert_eq!(world.outside.get().alerts.len(), 2);
    world.run_due().await;
    let told = ("ref-1".to_owned(), "blocked".to_owned());
    assert!(world.outside.get().states.contains(&told));

    world
        .processor("HandleStateChange", say(5, "CANCELLED"))
        .await
        .unwrap();
    assert_eq!(world.state_of(1), "cancelled");
    world
        .processor("HandleStateChange", say(6, "ACTIVE"))
        .await
        .unwrap();
    assert_eq!(world.state_of(1), "cancelled");
    assert_eq!(world.outside.get().alerts.len(), 3);
}
