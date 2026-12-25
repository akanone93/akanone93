// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Online approvals, tokens and stored shops.

use core::time::Duration;

use serde_json::{Value, json};

use crate::world::{Who, World, amount, card, payment};

fn asked(world: &World, reference: &str) -> Value {
    let _ = world;
    json!({
        "approvalRef": reference, "cardRef": "ref-1", "amount": amount("XAF", 200),
        "merchant": { "merchantRef": "shop-9", "name": "Web Shop", "category": "grocery",
            "country": "XA" },
        "expiresAt": "2026-12-01T12:00:00.000Z", "statement": "c3RhdGVtZW50",
    })
}

async fn open(world: &World, reference: &str) -> String {
    let answer = world
        .processor("HandleOnlineApprovalRequest", asked(world, reference))
        .await;
    assert_eq!(answer.unwrap()["accepted"], true);
    world
        .ask(&format!(
            "SELECT id::text || ' ' || state FROM cards.online_approval \
         WHERE approval_ref = '{reference}'"
        ))
        .split(' ')
        .next()
        .unwrap()
        .to_owned()
}

fn yes(id: &str, minor: i64, shop: &str) -> Value {
    json!({ "approvalId": id, "decision": "CARD_ONLINE_DECISION_APPROVE",
        "amount": amount("XAF", minor), "merchantRef": shop })
}

fn no(id: &str, decision: &str) -> Value {
    json!({ "approvalId": id, "decision": format!("CARD_ONLINE_DECISION_{decision}") })
}

// Verifies: CRD-060.
#[tokio::test(flavor = "multi_thread")]
async fn only_exactly_what_was_shown_is_approved_and_only_once() {
    let world = World::seeded().await;
    let id = open(&world, "a").await;
    assert_eq!(world.events("onlineApprovalRequested"), "1");
    for wrong in [
        yes(&id, 201, "shop-9"),
        yes(&id, 200, "shop-1"),
        no(&id, "APPROVE"),
    ] {
        let answer = world.me("AnswerOnlineApproval", wrong).await;
        assert_eq!(answer.unwrap_err(), "WLT-0002");
    }
    let session = world
        .by(
            Who::Session,
            "AnswerOnlineApproval",
            yes(&id, 200, "shop-9"),
        )
        .await;
    assert_eq!(session.unwrap_err(), "WLT-0012");
    let other = world
        .by(Who::Other, "AnswerOnlineApproval", yes(&id, 200, "shop-9"))
        .await;
    assert_eq!(other.unwrap_err(), "WLT-0004");
    let (one, two) = tokio::join!(
        world.me("AnswerOnlineApproval", yes(&id, 200, "shop-9")),
        world.me("AnswerOnlineApproval", no(&id, "DECLINE")),
    );
    assert!(one.is_ok() != two.is_ok(), "{one:?} {two:?}");
    let out = world.outside.get();
    let sent = out.approved.len() + out.declined.len();
    assert_eq!(sent, 1);
    assert!(
        out.approved
            .iter()
            .all(|a| *a == ("a".to_owned(), 200, "shop-9".to_owned()))
    );
}

// Verifies: CRD-061.
// Example: CRD-061/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_yes_is_a_no() {
    let world = World::seeded().await;
    let id = open(&world, "a").await;
    world.after(Duration::from_secs(301));
    let late = world
        .me("AnswerOnlineApproval", yes(&id, 200, "shop-9"))
        .await;
    assert_eq!(late.unwrap_err(), "WLT-1912");
    assert!(world.outside.get().declined.contains(&"a".to_owned()));
    assert_eq!(world.outside.get().approved.len(), 0);
}

// Verifies: CRD-061.
// Verifies: CRD-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_the_gate_did_not_get_in_time_is_never_sent() {
    let world = World::seeded().await;
    let id = open(&world, "a").await;
    world.outside.get().down = true;
    let silent = world
        .me("AnswerOnlineApproval", yes(&id, 200, "shop-9"))
        .await;
    assert_eq!(silent.unwrap_err(), "WLT-1908");
    world.after(Duration::from_secs(301));
    world.outside.get().down = false;
    world.run_due().await;
    assert_eq!(world.outside.get().approved.len(), 0);
    assert!(world.outside.get().declined.contains(&"a".to_owned()));
    for statement in [
        "UPDATE cards.online_approval SET state = 'waiting'",
        "UPDATE cards.online_approval SET amount_minor = 1",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}

// Verifies: CRD-062.
// Example: CRD-062/a.
#[tokio::test(flavor = "multi_thread")]
async fn not_me_declines_freezes_and_raises_suspicion() {
    let world = World::seeded().await;
    let id = open(&world, "a").await;
    let answer = world.me("AnswerOnlineApproval", no(&id, "NOT_ME")).await;
    assert_eq!(answer.unwrap()["state"], "not_me");
    assert_eq!(world.state_of(1), "frozen");
    assert_eq!(world.events("fraudSuspected"), "1");
    assert_eq!(world.outside.get().declined, ["a"]);
    let again = world
        .me("AnswerOnlineApproval", yes(&id, 200, "shop-9"))
        .await;
    assert_eq!(again.unwrap_err(), "WLT-1912");
}

// Verifies: CRD-063.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_app_only_the_allowed_method_is_used() {
    let world = World::seeded().await;
    world.outside.get().no_app = true;
    open(&world, "a").await;
    assert_eq!(world.outside.get().declined, ["a"]);
    // A code by SMS where the country does not permit it is a no.
    world.outside.get().fallback = Some("sms_code".to_owned());
    open(&world, "b").await;
    assert_eq!(world.outside.get().declined, ["a", "b"]);
    world.outside.get().fallback = Some("device_of_processor".to_owned());
    let id = open(&world, "c").await;
    let answer = world
        .me("AnswerOnlineApproval", yes(&id, 200, "shop-9"))
        .await;
    assert_eq!(answer.unwrap_err(), "WLT-1912");
    world.after(Duration::from_secs(301));
    world.run_due().await;
    assert!(!world.outside.get().declined.contains(&"c".to_owned()));
}

fn token(reference: &str, position: u32, state: &str, device: &str) -> Value {
    json!({ "cardRef": "ref-1", "tokenRef": reference, "position": position.to_string(),
        "state": state, "walletKind": "sample_wallet", "deviceLabelCode": device })
}

// Verifies: CRD-064.
// Verifies: CRD-065.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_is_bound_to_one_device_and_ends_with_loss_and_change_of_phone() {
    let world = World::seeded().await;
    world
        .processor("HandleTokenChange", token("t", 1, "active", "one"))
        .await
        .unwrap();
    assert_eq!(world.events("tokenChanged"), "1");
    let moved = world
        .processor("HandleTokenChange", token("t", 2, "active", "two"))
        .await;
    assert_eq!(moved.unwrap_err(), "WLT-0002");
    let holder = kit_ids::PartyId::parse(crate::world::PERSON).unwrap();
    world
        .module
        .remove_tokens_of(&mut world.context(), holder)
        .await
        .unwrap();
    assert_eq!(world.outside.get().removed.len(), 3);
    let revived = token("t", 3, "active", "one");
    world.processor("HandleTokenChange", revived).await.unwrap();
    let states = "SELECT string_agg(DISTINCT state, ' ') FROM cards.token";
    assert_eq!(world.ask(states), "removed");
    // A report of loss takes every token; one that comes afterwards goes too.
    world
        .processor("HandleTokenChange", token("u", 1, "active", "one"))
        .await
        .unwrap();
    let lost = json!({ "cardId": card(1), "reason": "CARD_REPLACE_REASON_LOST",
        "newCard": false });
    world.me("Replace", lost).await.unwrap();
    world.run_due().await;
    assert_eq!(world.ask(states), "removed");
    world
        .processor("HandleTokenChange", token("v", 1, "active", "one"))
        .await
        .unwrap();
    assert_eq!(world.ask(states), "removed");
    assert!(
        world
            .as_module("UPDATE cards.token SET state = 'active'")
            .is_err()
    );
}

// Verifies: CRD-064.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_does_not_work_takes_no_token_and_a_removal_is_proven() {
    let world = World::seeded().await;
    let add = json!({ "cardId": card(4), "phoneWallet": "sample_wallet", "deviceData": "ZA==" });
    let frozen = world.me("StartWalletProvisioning", add).await;
    assert_eq!(frozen.unwrap_err(), "WLT-1916");
    world.outside.get().down = true;
    let remove = json!({ "cardId": card(1), "tokenRef": "token-1" });
    let silent = world.me("RemoveToken", remove.clone()).await;
    assert_eq!(silent.unwrap_err(), "WLT-1908");
    world.outside.get().down = false;
    world.run_due().await;
    assert_eq!(world.outside.get().removed, ["token-1"]);
}

// Verifies: CRD-067.
#[tokio::test(flavor = "multi_thread")]
async fn a_shop_that_was_ended_gets_nothing_more() {
    let world = World::seeded().await;
    for (reference, at) in [("one", 0), ("two", 30)] {
        world.after(Duration::from_hours(24 * at));
        let mut online = payment("ref-1", reference, 300);
        online["channel"] = json!("CARD_CHANNEL_ONLINE");
        let answer = world.processor("HandleAuthorisation", online).await;
        assert_eq!(crate::world::decision(&answer), "approve");
    }
    let list = world
        .me("ListRecurring", json!({ "cardId": card(1) }))
        .await;
    let shop = list.unwrap()["entries"][0].clone();
    assert_eq!(shop["merchantRef"], "shop-1");
    assert_eq!(shop["nextDate"], "2027-01-30");
    let block = json!({ "cardId": card(1), "merchantRef": "shop-1" });
    world.me("BlockMerchant", block).await.unwrap();
    assert_eq!(
        world.decided("ref-1", "three", 300).await,
        "merchant_blocked"
    );
}
