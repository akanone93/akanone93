// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changed contents, mandates, urgent orders, what is missing, and other accounts of suppliers.

use business::{BusinessNameCheck, Facts, OutsideAccount};
use kit_contract::testing::{COMPANY, PERSON};
use kit_contract::{Approval, Body, Halted, Masked, UuidText};
use kit_ids::{PartyId, WalletId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::asking::{party, refused};
use crate::orders::{decides, vote};
use crate::world::{World, caller, id, supplier};

fn facts(creator: &str, units: i64, id_of: &str) -> (String, Facts) {
    let known = Facts {
        organisation: party(COMPANY),
        creator: PartyId::parse(creator).unwrap(),
        wallet: WalletId::parse(&id("wal", "a")).unwrap(),
        amount: Money::new(Currency::parse("XAF").unwrap(), units),
        movement_type: "payment_send".to_owned(),
        content_hash: "0".repeat(64),
        target: id("wal", "h"),
        deadline: None,
    };
    (id_of.to_owned(), known)
}

impl World {
    async fn told(&self, moved: &str, units: i64) {
        let (name, known) = facts(&id("pty", "h"), units, moved);
        self.others.said().engine.facts.insert(name.clone(), known);
        let mut context = self.context();
        let done = self.module.awaits_approval(&mut context, &name).await;
        done.unwrap();
    }

    /// The values of the refusal of a call.
    async fn details(&self, name: &str, key: u32, request: Value) -> Value {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = caller(name).call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Err(Halted::Refused(refused)) => Value::Object(refused.details),
            other => panic!("not refused: {}", other.is_ok()),
        }
    }

    fn knows_account(&self, end: &str, masked: &str) {
        let account = OutsideAccount {
            masked: Masked::parse(masked).unwrap(),
            hash: [7; 32],
            name_check: BusinessNameCheck::Match,
        };
        let mut said = self.others.said();
        said.engine.accounts.insert(id("xac", end), account);
    }
}

fn pay(supplier: &str, target: &str) -> Value {
    json!({ "sourceWallet": id("wal", "a"), "targetId": id("xac", target),
        "amount": { "currencyCode": "XAF", "minorUnits": "1000" }, "supplierId": supplier })
}

// Verifies: BUS-021.
// Example: BUS-021/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_content_discards_the_votes_and_tells_the_earlier_approver() {
    let world = World::three().await;
    let moved = id("mov", "a");
    world.told(&moved, 1000).await;
    let order = world.one("SELECT id FROM business.orders");
    decides(&world, false, 1, vote(&order, "APPROVE"))
        .await
        .unwrap();
    world.told(&moved, 1500).await;
    assert_eq!(world.order_state(&order), "draft");
    let held = "SELECT count(*) FROM business.vote WHERE NOT discarded";
    assert_eq!(world.one(held), "0");
    assert_eq!(
        world.one("SELECT content_version FROM business.orders"),
        "2"
    );
    assert_eq!(
        world.one("SELECT party_ids[1] FROM business.order_notice WHERE NOT told"),
        PERSON
    );
    let forged = world.as_module("UPDATE business.order_notice SET told = true");
    assert!(forged.unwrap_err().contains("permission denied"));
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    let open = "SELECT count(*) FROM business.order_notice WHERE NOT told";
    assert_eq!(world.one(open), "0");
    world.told(&moved, 1500).await;
    assert_eq!(world.order_state(&order), "waiting");
}

// Verifies: BUS-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_that_stricter_rules_would_not_allow_is_named() {
    let world = World::three().await;
    world.told(&id("mnd", "a"), 1000).await;
    let order = world.one("SELECT id FROM business.orders WHERE kind = 'mandate'");
    for (key, other) in [(1, false), (2, true)] {
        let done = decides(&world, other, key, vote(&order, "APPROVE")).await;
        assert!(done.is_ok(), "{key}: {done:?}");
    }
    assert_ne!(world.order_state(&order), "waiting");
    let rules = json!({ "rules": [{ "version": 1, "requiredTotal": 3,
        "newSupplier": "BUSINESS_CHOICE_ANY", "file": "BUSINESS_CHOICE_ANY" }] });
    let ask = caller("SetRules").showing(&[Approval::ApprovePlus]);
    let change = world.ask(&ask, "SetRules", 3, rules).await.unwrap();
    // The second administrator sees what the rules would have asked for (BUS-025).
    let listed = world.does("ListChanges", 4, json!({})).await.unwrap();
    let trial = &listed["changes"][0]["trial"];
    assert_eq!(trial["moreApprovers"], 1);
    assert_eq!(trial["bands"][0]["smallestPersons"], 4);
    world.second_approves(5, &change).await.unwrap();
    let named = "SELECT order_ids[1] FROM business.order_notice WHERE kind = 'mandates'";
    assert_eq!(world.one(named), order);
}

// Verifies: BUS-027.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_creator_marks_an_order_urgent() {
    let world = World::three().await;
    world.told(&id("mov", "a"), 1000).await;
    let order = world.one("SELECT id FROM business.orders");
    let refusable = json!({ "orderId": order, "urgent": true,
        "commentRef": id("nte", "a") });
    refused(world.does("AddComment", 1, refusable).await, "WLT-2150");
    assert_eq!(world.one("SELECT urgent FROM business.orders"), "f");
    let (name, mine) = facts(PERSON, 1000, &id("mov", "b"));
    world.others.said().engine.facts.insert(name.clone(), mine);
    let mut context = world.context();
    world
        .module
        .awaits_approval(&mut context, &name)
        .await
        .unwrap();
    let own = world.one(&format!(
        "SELECT id FROM business.orders WHERE content_id = '{name}'"
    ));
    let comment = json!({ "orderId": own, "urgent": true, "commentRef": id("nte", "b") });
    world.does("AddComment", 2, comment).await.unwrap();
    let urgent = format!("SELECT urgent FROM business.orders WHERE id = '{own}'");
    assert_eq!(world.one(&urgent), "t");
}

// Verifies: BUS-061, BUS-062.
// Example: BUS-062/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_supplier_names_its_time_and_another_account_warns() {
    let world = World::three().await;
    world.seed(&supplier(1, "a", PERSON, "waiting_period"));
    world.seed(&supplier(2, "c", PERSON, "active"));
    let waiting = crate::world::uuid(1);
    let details = world.details("PreparePayment", 1, pay(&waiting, "a")).await;
    assert!(details["usableFrom"].is_string(), "{details}");
    let active = crate::world::uuid(2);
    // Nobody can show the other account: it is not paid.
    let unknown = world.does("PreparePayment", 2, pay(&active, "b")).await;
    assert!(unknown.is_err());
    world.knows_account("b", "****9999");
    let done = world.does("PreparePayment", 3, pay(&active, "b")).await;
    let warning = &done.unwrap()["supplierWarning"];
    assert_eq!(warning["savedMasked"], "****1234");
    assert_eq!(warning["givenMasked"], "****9999");
    assert!(warning["changedAt"].is_string());
    let asked = world.others.said().engine.quoted.last().cloned();
    assert_eq!(asked.unwrap().total, 2);
}

// Verifies: BUS-017.
#[tokio::test(flavor = "multi_thread")]
async fn too_few_approvers_are_named_by_group() {
    let world = World::pair().await;
    let (name, few) = facts(PERSON, 1000, &id("mov", "a"));
    world.others.said().engine.facts.insert(name.clone(), few);
    let mut context = world.context();
    let done = world.module.awaits_approval(&mut context, &name).await;
    assert!(done.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "0");
    let told = world.as_module(&format!(
        "SELECT business.create_order(jsonb_build_object('id', gen_random_uuid(),
            'account', '{}', 'creator', '{PERSON}', 'kind', 'payment', 'service', 'payments',
            'content_id', '{name}', 'wallet', '{}', 'amount', '1000', 'currency', 'XAF',
            'new_supplier', false, 'hash', repeat('0', 64), 'urgent', false,
            'lifetime', '3600'))",
        id("biz", "a"),
        id("wal", "a")
    ));
    assert!(told.unwrap().contains("APPROVERS_MISSING"));
}
