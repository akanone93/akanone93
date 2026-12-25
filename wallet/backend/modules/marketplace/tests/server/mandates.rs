// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on mandates: above the limit, twice in a period, after the end, after a stop, of
//! another partner, and by changing what was approved.

use serde_json::{Value, json};

use crate::world::{World, id};

fn money(minor: i64) -> Value {
    json!({ "currencyCode": "XAF", "minorUnits": minor.to_string() })
}

fn refused(code: &str) -> Result<Value, String> {
    Err(code.to_owned())
}

async fn charge(world: &World, key: u32, minor: i64, reference: &str) -> Result<Value, String> {
    let body = json!({ "mandateId": id("mnd", "0a"), "amount": money(minor),
        "reference": reference });
    world.partner_does("ChargeMandate", key, body).await
}

// Verifies: MKT-051, MKT-052.
// Example: MKT-051/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_charges_together_never_pass_the_period() {
    let world = World::new().await;
    world.mandates(500);
    assert_eq!(charge(&world, 1, 501, "R-0").await, refused("WLT-2210"));
    charge(&world, 2, 500, "R-1").await.unwrap();
    charge(&world, 3, 400, "R-2").await.unwrap();
    let (one, two) = tokio::join!(charge(&world, 4, 100, "R-3"), charge(&world, 5, 100, "R-4"));
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let used = "SELECT sum(amount) FROM market.charge";
    assert_eq!(world.one(used), "1000");
    // The same reference is the same charge, never a second one.
    let first = charge(&world, 2, 500, "R-1").await.unwrap();
    assert_eq!(charge(&world, 6, 500, "R-1").await.unwrap(), first);
    assert_eq!(charge(&world, 7, 100, "R-1").await, refused("WLT-2207"));
    assert_eq!(world.one(used), "1000");
}

// Verifies: MKT-050, MKT-051.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_end_a_stop_or_for_another_partner_nothing_is_charged() {
    let world = World::new().await;
    world.mandates(500);
    let body = json!({ "mandateId": id("mnd", "0a") });
    let done = world.customer_does("EndMandate", 1, body).await.unwrap();
    assert_eq!(done["state"], "MARKET_MANDATE_STATE_ENDED");
    assert_eq!(world.others.said().mandates_ended.len(), 1);
    assert_eq!(charge(&world, 2, 1, "R-1").await, refused("WLT-2210"));

    let world = World::new().await;
    world.mandates(500);
    world.seed(
        "market.mandate",
        "UPDATE market.mandate SET valid_to = transaction_timestamp()",
    );
    assert_eq!(charge(&world, 1, 1, "R-1").await, refused("WLT-2210"));

    let world = World::new().await;
    world.mandates(500);
    world.stopped();
    assert_eq!(charge(&world, 1, 1, "R-1").await, refused("WLT-2210"));

    let world = World::new().await;
    world.mandates(500);
    world.as_second_partner();
    assert_eq!(charge(&world, 1, 1, "R-1").await, refused("WLT-0004"));
    assert_eq!(world.others.said().charges.len(), 0);
}

// Verifies: MKT-050, MKT-052.
#[tokio::test(flavor = "multi_thread")]
async fn approved_terms_and_charges_cannot_be_written_by_hand() {
    let world = World::new().await;
    world.mandates(500);
    let insert = format!(
        "INSERT INTO market.charge (movement_id, mandate_id, partner_id, reference, amount,
         state, asked_at, cause_id) VALUES ('{}', '{}', '{}', 'x', 1, 'done', now(),
         gen_random_uuid())",
        id("mov", "0a"),
        id("mnd", "0a"),
        id("ptn", "0a")
    );
    for statement in [
        "UPDATE market.mandate SET max_per_period = 5000".to_owned(),
        "UPDATE market.mandate SET valid_to = now() + interval '9 years'".to_owned(),
        insert,
    ] {
        assert!(world.as_module(&statement).is_err(), "{statement}");
    }
    let beyond = json!({ "miniAppId": id("mna", "0a"), "maxPerCharge": money(1),
        "maxPerPeriod": money(50_001), "period": "MARKET_PERIOD_MONTH",
        "validTo": "2099-01-01T00:00:00.000Z" });
    let done = world.customer_does("ApproveMandate", 1, beyond).await;
    assert_eq!(done, refused("WLT-2210"));
}
