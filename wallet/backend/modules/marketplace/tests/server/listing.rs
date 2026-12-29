// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the list shows, and a statement that adds up to the movements.

use kit_contract::Caller;
use kit_ids::MovementId;
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::world::{World, caller, id};

async fn listed(world: &World, key: u32, signed_in: bool) -> Vec<String> {
    let mut ask = caller("ListMiniApps", Caller::Customer);
    if signed_in {
        ask = ask.showing(&[kit_contract::Approval::Session]);
    }
    let answer = world.ask(&ask, "ListMiniApps", key, json!({})).await;
    let apps = answer.unwrap()["miniApps"].clone();
    let apps = apps.as_array().cloned().unwrap_or_default();
    apps.iter()
        .map(|a| a["miniAppId"].as_str().unwrap().to_owned())
        .collect()
}

async fn statement(world: &World, key: u32) -> Value {
    let body = json!({ "partnerId": id("ptn", "0a"), "from": "2000-01-01",
        "to": "2099-12-31" });
    world.partner_does("GetStatement", key, body).await.unwrap()
}

fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

// Verifies: MKT-060, MKT-061.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_mini_app_and_one_for_another_age_are_not_listed() {
    let world = World::new().await;
    let (first, second) = (id("mna", "0a"), id("mna", "0g"));
    assert_eq!(
        listed(&world, 1, false).await,
        [first.clone(), second.clone()]
    );
    world.stopped();
    assert_eq!(
        listed(&world, 2, false).await,
        std::slice::from_ref(&second)
    );
    world.seed("market.version", "UPDATE market.version SET age_limit = 18");
    world.others.said().age = None;
    assert_eq!(listed(&world, 3, true).await.len(), 0);
    world.others.said().age = Some(30);
    assert_eq!(listed(&world, 4, true).await, [second]);
}

// Verifies: MKT-063, MKT-064.
#[tokio::test(flavor = "multi_thread")]
async fn a_statement_adds_up_to_the_movements_and_is_of_one_partner() {
    let world = World::new().await;
    world.payments("paid");
    let amount = json!({ "currencyCode": "XAF", "minorUnits": "200" });
    let body = json!({ "requestId": id("req", "0a"), "amount": amount });
    let refund = world.partner_does("RefundPayment", 1, body).await.unwrap();
    // A refund that the engine has not finished is in no statement.
    assert_eq!(
        statement(&world, 2).await["refunds"]["minorUnits"],
        Value::Null
    );
    let movement = MovementId::parse(refund["movementId"].as_str().unwrap()).unwrap();
    let mut context = world.context();
    let done = world
        .module
        .movement_finished(&mut context, movement, true, xaf(3));
    done.await.unwrap();
    let stated = statement(&world, 3).await;
    let minor = |field: &str| stated[field]["minorUnits"].as_str().unwrap().to_owned();
    assert_eq!(
        [
            minor("payments"),
            minor("refunds"),
            minor("fees"),
            minor("net")
        ],
        ["1000", "200", "3", "797"]
    );
    world.as_second_partner();
    let body = json!({ "partnerId": id("ptn", "0a"), "from": "2000-01-01",
        "to": "2099-12-31" });
    let done = world.partner_does("GetStatement", 4, body).await;
    assert_eq!(done, Err("WLT-0004".to_owned()));
}

// Verifies: MKT-060, MKT-061.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_and_the_frame_name_the_ways_to_reach_the_partner() {
    let world = World::new().await;
    world.seed(
        "market.version",
        "UPDATE market.version SET categories = '{travel,food}' WHERE state = 'live'",
    );
    let body = json!({ "partnerId": id("ptn", "0a"), "incidentContactsRef": "vault.new",
        "complaintChannelRef": "vault.complaints", "contactRef": "vault.desk",
        "openingHours": [] });
    world.partner_does("PutContacts", 1, body).await.unwrap();
    let ask = caller("ListMiniApps", Caller::Customer);
    let list = world.ask(&ask, "ListMiniApps", 2, json!({})).await.unwrap();
    assert_eq!(list["categories"], json!(["food", "travel"]));
    let first = &list["miniApps"][0];
    assert_eq!(first["categories"], json!(["travel", "food"]));
    assert_eq!(first["contactRef"], "vault.desk");
    assert_eq!(first["complaintChannelRef"], "vault.complaints");
    assert_eq!(first["paid"], Value::Null, "no place is paid");
    let open = world.customer_opens(3, "0a").await.unwrap();
    assert_eq!(open["contactRef"], "vault.desk");
    assert_eq!(open["complaintChannelRef"], "vault.complaints");
}
