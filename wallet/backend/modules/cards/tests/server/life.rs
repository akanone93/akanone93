// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Activation, freeze, loss.

use core::time::Duration;

use serde_json::{Value, json};

use crate::world::{DAY, OTHER, PERSON, Who, World, card};

fn digits(n: u32, last_four: &str) -> Value {
    json!({ "cardId": card(n), "lastFour": last_four })
}

fn one(n: u32) -> Value {
    json!({ "cardId": card(n) })
}

/// What staff send, with the note of the reason.
fn noted(n: u32) -> Value {
    json!({ "cardId": card(n), "noteCode": "seen" })
}

fn lost(n: u32, reason: &str, new_card: bool) -> Value {
    json!({
        "cardId": card(n), "reason": format!("CARD_REPLACE_REASON_{reason}"),
        "newCard": new_card,
    })
}

// Verifies: CRD-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_letter_activates_nothing() {
    let world = World::seeded().await;
    let right = digits(3, "4242");
    let other = world.by(Who::Other, "Activate", right.clone()).await;
    assert_eq!(other.unwrap_err(), "WLT-0004");
    let without = world.by(Who::Session, "Activate", right.clone()).await;
    assert_eq!(without.unwrap_err(), "WLT-0012");
    let neither = world.me("Activate", one(3)).await;
    assert_eq!(neither.unwrap_err(), "WLT-0002");
    assert_eq!(world.state_of(3), "sent");
    let done = world.me("Activate", right).await.unwrap();
    assert_eq!(done["card"]["state"], "CARD_STATE_ACTIVE");
    assert_eq!(world.events("activated"), "1");
}

// Verifies: CRD-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_guardian_does_not_activate_the_card_of_a_child() {
    let world = World::seeded().await;
    world.by_the_owner(&format!(
        "UPDATE cards.card SET holder = '{OTHER}', controller = '{PERSON}' WHERE id = '{}';",
        card(3)
    ));
    let guardian = world.me("Activate", digits(3, "4242")).await;
    assert_eq!(guardian.unwrap_err(), "WLT-0004");
    world
        .by(Who::Other, "Activate", digits(3, "4242"))
        .await
        .unwrap();
}

// Verifies: CRD-021.
// Example: CRD-021/a.
#[tokio::test(flavor = "multi_thread")]
async fn guesses_are_counted_until_staff_release_the_card() {
    let world = World::seeded().await;
    let key = world.key();
    for turn in [key, key, world.key()] {
        let wrong = world
            .send(Who::Me, turn, "Activate", digits(3, "0000"))
            .await;
        assert_eq!(wrong.unwrap_err(), "WLT-1905");
    }
    let third = world.me("Activate", digits(3, "1111")).await;
    assert_eq!(third.unwrap_err(), "WLT-1906");
    let right = world.me("Activate", digits(3, "4242")).await;
    assert_eq!(right.unwrap_err(), "WLT-1906");
}

// Verifies: CRD-021.
#[tokio::test(flavor = "multi_thread")]
async fn staff_release_a_locked_card_and_guesses_at_once_gain_nothing() {
    let world = World::seeded().await;
    let guesses = tokio::join!(
        world.me("Activate", digits(3, "0001")),
        world.me("Activate", digits(3, "0002")),
        world.me("Activate", digits(3, "0003")),
        world.me("Activate", digits(3, "0004")),
        world.me("Activate", digits(3, "0005")),
    );
    let all = [guesses.0, guesses.1, guesses.2, guesses.3, guesses.4];
    let counted = all
        .iter()
        .filter(|a| **a == Err("WLT-1905".to_owned()))
        .count();
    assert!(counted <= 2, "{all:?}");
    let right = world.me("Activate", digits(3, "4242")).await;
    assert_eq!(right.unwrap_err(), "WLT-1906");
    world
        .by(Who::Staff, "ReleaseActivation", noted(3))
        .await
        .unwrap();
    world.me("Activate", digits(3, "4242")).await.unwrap();
}

// Verifies: CRD-022.
// Example: CRD-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_is_not_activated_is_reminded_and_then_cancelled() {
    let world = World::seeded().await;
    world.after(DAY * 31);
    world.run_due().await;
    world.run_due().await;
    assert_eq!(world.events("activationDue"), "2");
    assert_eq!(world.state_of(3), "sent");
    world.after(DAY * 61);
    world.run_due().await;
    assert_eq!(world.state_of(3), "cancelled");
    let told = ("ref-3".to_owned(), "cancelled".to_owned());
    assert!(world.outside.get().states.contains(&told));
}

// Verifies: CRD-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_freeze_counts_at_once_also_while_the_processor_is_down() {
    let world = World::seeded().await;
    world.outside.get().down = true;
    let frozen = world.by(Who::Session, "Freeze", one(1)).await.unwrap();
    assert_eq!(frozen["card"]["state"], "CARD_STATE_FROZEN");
    assert_eq!(world.decided("ref-1", "after", 100).await, "card_state");
    assert_eq!(world.outside.get().holds.len(), 0);
    world.run_due().await;
    assert_eq!(world.outside.get().states.len(), 0);
    world.outside.get().down = false;
    world.run_due().await;
    let told = ("ref-1".to_owned(), "frozen".to_owned());
    assert!(world.outside.get().states.contains(&told));
}

// Verifies: CRD-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_freeze_while_the_money_is_reserved_refuses_the_payment() {
    let world = World::seeded().await;
    world.outside.get().pay_delay = Duration::from_millis(300);
    let (paid, froze) = tokio::join!(world.decided("ref-1", "race", 100), async {
        while world.outside.get().holds.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        world.by(Who::Session, "Freeze", one(1)).await
    });
    froze.unwrap();
    assert_eq!(paid, "card_state");
    assert_eq!(world.outside.get().holds.len(), 0);
}

// Verifies: CRD-024.
#[tokio::test(flavor = "multi_thread")]
async fn only_who_froze_or_the_controller_lifts_a_freeze() {
    let world = World::seeded().await;
    world.outside.get().child = true;
    world.by_the_owner(&format!(
        "UPDATE cards.card SET holder = '{OTHER}', controller = '{PERSON}', state = 'frozen', \
         frozen_by = '{PERSON}' WHERE id = '{}';",
        card(1)
    ));
    let child = world.by(Who::Other, "Unfreeze", one(1)).await;
    assert_eq!(child.unwrap_err(), "WLT-0005");
    let session = world.by(Who::Session, "Unfreeze", one(1)).await;
    assert_eq!(session.unwrap_err(), "WLT-0012");
    // A guardian who is one no longer lifts nothing.
    world.outside.get().child = false;
    let former = world.me("Unfreeze", one(1)).await;
    assert_eq!(former.unwrap_err(), "WLT-1920");
    world.outside.get().child = true;
    world.me("Unfreeze", one(1)).await.unwrap();
    let blocked = world.me("Unfreeze", one(5)).await;
    assert_eq!(blocked.unwrap_err(), "WLT-1907");
}

// Verifies: CRD-025.
// Example: CRD-025/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_card_never_works_again() {
    let world = World::seeded().await;
    let done = world
        .by(Who::Session, "Replace", lost(1, "STOLEN", true))
        .await;
    let done = done.unwrap();
    assert_eq!(done["card"]["state"], "CARD_STATE_REPLACED");
    assert_eq!(done["card"]["blockReason"], "CARD_BLOCK_REASON_STOLEN");
    assert_eq!(done["newCard"]["replacesId"], card(1));
    assert_eq!(world.decided("ref-1", "thief", 100).await, "card_state");
    for name in ["Unfreeze", "Activate"] {
        let back = world.me(name, one(1)).await;
        assert!(back.is_err(), "{name}");
    }
    let lifted = world.by(Who::Staff, "Unblock", noted(8)).await;
    assert_eq!(lifted.unwrap_err(), "WLT-1907");
    // The database holds the same, whoever writes.
    for change in ["state = 'active'", "block_reason = 'risk'"] {
        let refused = world.as_module(&format!(
            "UPDATE cards.card SET {change} WHERE id = '{}'",
            card(8)
        ));
        assert!(refused.unwrap_err().contains("WC003"), "{change}");
    }
}

// Verifies: CRD-025.
// Verifies: CRD-026.
#[tokio::test(flavor = "multi_thread")]
async fn a_loss_blocks_also_while_a_replacement_waits() {
    let world = World::seeded().await;
    let damaged = world.me("Replace", lost(1, "DAMAGED", true)).await.unwrap();
    let waiting = damaged["newCard"]["id"].clone();
    assert_eq!(damaged["card"]["state"], "CARD_STATE_ACTIVE");
    let stolen = world
        .by(Who::Session, "Replace", lost(1, "STOLEN", true))
        .await;
    let stolen = stolen.unwrap();
    assert_eq!(stolen["card"]["state"], "CARD_STATE_REPLACED");
    assert_eq!(stolen["card"]["replacedById"], waiting);
    assert_eq!(world.outside.get().issued.len(), 1);
}

// Verifies: CRD-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_of_staff_holds_until_staff_lift_it() {
    let world = World::seeded().await;
    let block =
        json!({ "cardId": card(1), "reason": "CARD_BLOCK_REASON_RISK", "noteCode": "seen" });
    world.by(Who::Staff, "Block", block).await.unwrap();
    assert_eq!(world.decided("ref-1", "blocked", 100).await, "card_state");
    let holder = world.me("Unfreeze", one(1)).await;
    assert_eq!(holder.unwrap_err(), "WLT-1907");
    world.outside.get().down = true;
    let unconfirmed = world.by(Who::Staff, "Unblock", noted(1)).await;
    assert_eq!(unconfirmed.unwrap_err(), "WLT-1908");
    assert_eq!(world.state_of(1), "blocked");
    world.outside.get().down = false;
    world.by(Who::Staff, "Unblock", noted(1)).await.unwrap();
    assert_eq!(world.decided("ref-1", "lifted", 100).await, "approve");
}
