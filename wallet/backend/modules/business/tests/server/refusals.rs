// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every operation of orders, rules and suppliers refuses the user without the right, outside
//! the accounts of the right and above its ceiling, and changes nothing.

use kit_contract::Approval;
use kit_contract::testing::PERSON;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::orders::vote;
use crate::world::{World, caller, id, uuid};

impl World {
    /// The operation as `PERSON`, with the heaviest approval that its declaration names.
    async fn tries(&self, name: &str, key: u32, request: Value) -> Result<Value, String> {
        let plus = ["SetRules", "SetSubstitute", "SetOptions", "ConfirmSupplier"];
        let mut ask = caller(name);
        if plus.contains(&name) {
            ask = ask.showing(&[Approval::ApprovePlus]);
        }
        self.ask(&ask, name, key, request).await
    }

    /// `PERSON` keeps a right on payments over these accounts and up to this amount only.
    fn narrows(&self, scope: &str, ceiling: &str) {
        self.seed(&format!(
            "UPDATE business.member SET administer = false, rights = '[{{\"service\":\
             \"BUSINESS_RIGHT_SERVICE_PAYMENTS\",\"actions\":[\"BUSINESS_ACTION_VIEW\",\
             \"BUSINESS_ACTION_CREATE\",\"BUSINESS_ACTION_APPROVE\"],{scope}{ceiling}}}]' \
             WHERE party_id = '{PERSON}';"
        ));
    }
}

fn payment() -> Value {
    json!({ "sourceWallet": id("wal", "a"), "targetId": id("xac", "h"),
        "amount": { "currencyCode": "XAF", "minorUnits": "1000" } })
}

// Verifies: BUS-012, BUS-019.
// Example: BUS-019/a.
#[tokio::test(flavor = "multi_thread")]
async fn no_operation_is_open_without_its_right() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    world.seed(&format!(
        "UPDATE business.member SET administer = false, rights = '[]'
         WHERE party_id = '{PERSON}';"
    ));
    let before = world.changes();
    let supplier = uuid(1);
    let substitute = json!({ "fromParty": id("pty", "h"), "toParty": PERSON,
        "fromDate": "2026-12-01", "toDate": "2026-12-02" });
    let cases = [
        ("SetRules", json!({ "rules": [] })),
        ("SetSubstitute", substitute),
        (
            "SetOptions",
            json!({ "options": [{ "key": "business.reminderAfter", "value": "3600" }] }),
        ),
        ("TryRules", json!({ "rules": [] })),
        ("PreparePayment", payment()),
        ("ListOrders", json!({})),
        ("GetOrder", json!({ "orderId": order })),
        ("DecideApproval", vote(&order, "DECLINE")),
        ("WithdrawOrder", json!({ "orderId": order })),
        ("ListSuppliers", json!({})),
        ("AddSupplier", json!({ "externalRef": id("xac", "a") })),
        (
            "ChangeSupplier",
            json!({ "supplierId": supplier, "externalRef": id("xac", "a") }),
        ),
        ("RemoveSupplier", json!({ "supplierId": supplier })),
        ("ConfirmSupplier", json!({ "supplierId": supplier })),
    ];
    for (key, (name, request)) in (10..).zip(cases) {
        let done = world.tries(name, key, request).await;
        assert_eq!(done, Err("WLT-2150".to_owned()), "{name}");
    }
    // A user with no right neither sees nor comments the order of somebody else.
    let comment = json!({ "orderId": order, "commentRef": id("nte", "a") });
    refused(world.tries("AddComment", 30, comment).await, "WLT-0004");
    let waiting = world.tries("ListWaiting", 31, json!({})).await.unwrap();
    assert!(waiting.get("orders").is_none(), "{waiting}");
    assert_eq!(world.changes(), before);
}

// Verifies: BUS-012, BUS-026.
#[tokio::test(flavor = "multi_thread")]
async fn accounts_and_ceilings_outside_the_right_stay_closed() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    let shown = world.tries("ListOrders", 1, json!({})).await.unwrap();
    assert_eq!(shown["orders"].as_array().map(Vec::len), Some(1));
    let elsewhere = format!("\"walletScope\":[\"{}\"]", id("wal", "c"));
    world.narrows(&elsewhere, "");
    let request = json!({ "orderId": order });
    let comment = json!({ "orderId": order, "commentRef": id("nte", "a") });
    for name in ["ListOrders", "ListWaiting"] {
        let listed = world.tries(name, 2, json!({})).await.unwrap();
        assert!(listed.get("orders").is_none(), "{name}: {listed}");
    }
    refused(
        world.tries("GetOrder", 3, request.clone()).await,
        "WLT-0004",
    );
    refused(world.tries("AddComment", 4, comment).await, "WLT-0004");
    refused(
        world.tries("WithdrawOrder", 5, request.clone()).await,
        "WLT-2150",
    );
    refused(
        world.tries("PreparePayment", 6, payment()).await,
        "WLT-2150",
    );
    let low = ",\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"999\"}";
    world.narrows("\"allAccounts\":true", low);
    refused(
        world.tries("PreparePayment", 7, payment()).await,
        "WLT-2150",
    );
    refused(world.tries("WithdrawOrder", 8, request).await, "WLT-2150");
    refused(
        world
            .tries("DecideApproval", 9, vote(&order, "DECLINE"))
            .await,
        "WLT-2150",
    );
    assert_eq!(world.order_state(&order), "waiting");
}
