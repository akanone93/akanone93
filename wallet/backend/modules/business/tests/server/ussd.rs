// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deciding on USSD: only payments, only with the PIN, nothing without it.

use kit_contract::Channel;
use kit_contract::testing::PERSON;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::orders::{decides_on, vote};
use crate::world::{TWO, World, id, order, uuid};

const VOTES: &str = "SELECT count(*) FROM business.vote";

impl World {
    async fn on_ussd(&self, key: u32, request: Value) -> Result<Value, String> {
        decides_on(self, Channel::Ussd, false, key, request).await
    }
}

// Verifies: BUS-122.
// Example: BUS-122/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_vote_on_ussd_needs_the_pin_of_a_living_session_for_this_payment() {
    let world = World::three().await;
    let waiting = world.awaits("a", &id("pty", "h")).await.unwrap();
    // The session ended before the PIN: nobody confirms it, and nothing is stored.
    let ended = world.on_ussd(1, vote(&waiting, "APPROVE")).await;
    assert!(ended.is_err());
    let declined = world.on_ussd(2, vote(&waiting, "DECLINE")).await;
    // A decline without the PIN is refused as well.
    refused(declined, "WLT-0012");
    world.others.said().wrong_pin = true;
    assert!(world.on_ussd(3, vote(&waiting, "APPROVE")).await.is_err());
    world.others.said().wrong_pin = false;
    // A PIN for another payment.
    world.others.said().pin_for = Some("1".repeat(64));
    assert!(world.on_ussd(4, vote(&waiting, "APPROVE")).await.is_err());
    assert_eq!(world.one(VOTES), "0");
    world.others.said().pin_for = Some("0".repeat(64));
    let done = world.on_ussd(5, vote(&waiting, "APPROVE")).await;
    assert_eq!(done.unwrap()["state"], "BUSINESS_ORDER_STATE_WAITING");
    assert_eq!(world.one(VOTES), "1");
}

// Verifies: BUS-122.
#[tokio::test(flavor = "multi_thread")]
async fn files_and_salary_orders_are_neither_listed_nor_decided_on_ussd() {
    let world = World::three().await;
    world.others.said().pin_for = Some("0".repeat(64));
    world.seed(&order(1, &id("pty", "h"), "waiting", TWO));
    world.seed(
        "UPDATE business.orders SET kind = 'file', service = 'salary',
            content_id = 'blk_01jv000000e00800000000000a';",
    );
    let file = uuid(1);
    let mut request = vote(&file, "APPROVE");
    request["contentHash"] = json!("ab".repeat(32));
    assert!(world.on_ussd(1, request).await.is_err());
    // The database refuses it too, whoever asks as the module.
    let forced = world.as_module(&format!(
        "SELECT business.cast_vote('{}', '{file}', '{PERSON}', true, 1, repeat('ab', 32),
            'apr_01jv000000e00800000000000a', NULL, '2026-12-01', true)",
        id("biz", "a")
    ));
    assert!(forced.unwrap().contains("NOT_USSD"));
    let listed = world.as_module(&format!(
        "SELECT business.list_waiting('{}', '{PERSON}', '2026-12-01', NULL, true) -> 'orders'",
        id("biz", "a")
    ));
    assert_eq!(listed.unwrap().lines().last(), Some("[]"));
    assert_eq!(world.one(VOTES), "0");
}
