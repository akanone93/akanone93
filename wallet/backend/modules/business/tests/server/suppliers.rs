// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Suppliers and prepared payments: two persons, the waiting time, changed bank details and
//! what happens to open orders.

use business::{BusinessNameCheck, OutsideAccount};
use kit_contract::Masked;
use kit_contract::testing::PERSON;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::world::{World, caller, id};

impl World {
    /// The outside account `end` that `parties` knows.
    pub(crate) fn knows(&self, end: &str, hash: u8, name_check: BusinessNameCheck) {
        let account = OutsideAccount {
            masked: Masked::parse("****1234").unwrap(),
            hash: [hash; 32],
            name_check,
        };
        let mut said = self.others.said();
        said.engine.accounts.insert(id("xac", end), account);
    }

    async fn pays(&self, key: u32, supplier: &Value, target: &str) -> Result<Value, String> {
        let request = json!({ "sourceWallet": id("wal", "a"), "targetId": target,
            "amount": { "currencyCode": "XAF", "minorUnits": "1000" },
            "supplierId": supplier["supplierId"] });
        self.does("PreparePayment", key, request).await
    }

    async fn added(&self, key: u32, end: &str) -> Result<Value, String> {
        let request = json!({ "externalRef": id("xac", end) });
        let done = self.does("AddSupplier", key, request).await;
        done.map(|answer| answer["supplier"].clone())
    }
}

fn confirm(supplier: &Value) -> Value {
    json!({ "supplierId": supplier["supplierId"] })
}

// Verifies: BUS-060, BUS-061.
// Example: BUS-061/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_supplier_needs_two_persons_and_its_waiting_time() {
    let world = World::three().await;
    world.knows("a", 1, BusinessNameCheck::Match);
    let supplier = world.added(1, "a").await.unwrap();
    assert_eq!(supplier["state"], "BUSINESS_SUPPLIER_STATE_PROPOSED");
    assert_eq!(world.added(1, "a").await.unwrap(), supplier);
    refused(world.pays(2, &supplier, &id("xac", "a")).await, "WLT-2170");
    refused(
        world.does("ConfirmSupplier", 3, confirm(&supplier)).await,
        "WLT-2171",
    );
    let done = world.second("ConfirmSupplier", 4, confirm(&supplier)).await;
    let state = &done.unwrap()["supplier"]["state"];
    assert_eq!(state, "BUSINESS_SUPPLIER_STATE_WAITING_PERIOD");
    refused(world.pays(5, &supplier, &id("xac", "a")).await, "WLT-2170");
    let forced = world.as_module("UPDATE business.supplier SET state = 'active'");
    assert!(forced.unwrap_err().contains("permission denied"));
    world.seed("UPDATE business.supplier SET usable_from = transaction_timestamp();");
    let mut context = world.context();
    world.module.run_suppliers(&mut context).await.unwrap();
    let paid = world.pays(6, &supplier, &id("xac", "a")).await.unwrap();
    assert_eq!(paid["supplierState"], "BUSINESS_SUPPLIER_STATE_ACTIVE");
}

// Verifies: BUS-060, BUS-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_name_check_needs_a_reason_and_no_answer_adds_nothing() {
    let world = World::three().await;
    world.others.said().engine.silent = true;
    assert!(world.added(1, "a").await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.supplier"), "0");
    world.others.said().engine.silent = false;
    refused(world.added(2, "a").await, "WLT-0004");
    world.knows("a", 1, BusinessNameCheck::NoMatch);
    let supplier = world.added(3, "a").await.unwrap();
    let bare = world.second("ConfirmSupplier", 4, confirm(&supplier)).await;
    assert!(bare.is_err(), "{bare:?}");
    let mut reasoned = confirm(&supplier);
    reasoned["reasonRef"] = json!(id("nte", "a"));
    world.second("ConfirmSupplier", 5, reasoned).await.unwrap();
    world.seed(&format!(
        "UPDATE business.member SET rights = '[]' WHERE party_id = '{PERSON}';"
    ));
    for (name, request) in [
        ("AddSupplier", json!({ "externalRef": id("xac", "a") })),
        ("RemoveSupplier", confirm(&supplier)),
        ("ConfirmSupplier", confirm(&supplier)),
    ] {
        let done = world.ask(&caller(name), name, 6, request).await;
        refused(done, "WLT-2150");
    }
}

// Verifies: BUS-062, BUS-063.
#[tokio::test(flavor = "multi_thread")]
async fn changed_or_removed_suppliers_return_their_open_orders() {
    let world = World::three().await;
    world.knows("a", 1, BusinessNameCheck::Match);
    world.knows("c", 2, BusinessNameCheck::Match);
    let supplier = world.added(1, "a").await.unwrap();
    world
        .second("ConfirmSupplier", 2, confirm(&supplier))
        .await
        .unwrap();
    world.seed("UPDATE business.supplier SET usable_from = transaction_timestamp();");
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    let link = format!(
        "UPDATE business.orders SET supplier_id = '{}' WHERE id = '{order}';",
        supplier["supplierId"].as_str().unwrap()
    );
    world.seed(&link);
    // Other details than the saved ones: the rules see a new supplier.
    let quoted = world.pays(3, &supplier, &id("xac", "c")).await;
    assert!(quoted.is_ok(), "{quoted:?}");
    let changed = json!({ "supplierId": supplier["supplierId"], "externalRef": id("xac", "c") });
    let done = world.does("ChangeSupplier", 4, changed).await.unwrap();
    assert_eq!(
        done["supplier"]["state"],
        "BUSINESS_SUPPLIER_STATE_PROPOSED"
    );
    assert_eq!(world.order_state(&order), "draft");
    let gone = world.does("RemoveSupplier", 5, confirm(&supplier)).await;
    assert_eq!(gone.unwrap()["state"], "BUSINESS_SUPPLIER_STATE_REMOVED");
    refused(world.pays(6, &supplier, &id("xac", "c")).await, "WLT-0004");
    let again = world.added(7, "a").await.unwrap();
    assert_eq!(again["state"], "BUSINESS_SUPPLIER_STATE_PROPOSED");
}
