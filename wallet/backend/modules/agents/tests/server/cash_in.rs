// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash-in: what is refused, what is recorded once and what is told.

use kit_contract::UuidText;
use kit_ids::{MovementId, PartyId};
use serde_json::{Value, json};

use crate::seed;
use crate::shifts::{etb, fix};
use crate::stage::CUSTOMER;
use crate::world::{ME, World};

pub(crate) const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

/// The network with an open shift of the agent, float and a customer to find.
pub(crate) fn counter(world: &World) {
    world.network();
    world.by_hand(&[seed::shift_row(1, ME)]);
    let mut outside = world.outside.state();
    outside.customer = Some(PartyId::parse(CUSTOMER).unwrap());
    let float = seed::wallet(1).to_string();
    outside.balances.insert(float, 10_000_000);
}

pub(crate) fn deposit(amount: i64) -> Value {
    json!({"outletId": seed::outlet(1), "customerPhone": "+251911000000",
        "payer": "AGENT_PAYER_CUSTOMER", "amount": etb(amount), "fix": fix()})
}

pub(crate) async fn ended(world: &World, quote: &Value, completed: bool) {
    let quote = UuidText::parse(quote["quote"]["quoteId"].as_str().unwrap()).unwrap();
    let failed = "mov_01m8qedc00e008000000000002";
    let movement = MovementId::parse(if completed { MOVEMENT } else { failed }).unwrap();
    let mut context = world.context();
    world
        .module
        .service_ended(&mut context, quote, movement, completed)
        .await
        .unwrap();
}

async fn refused(world: &World, key: u32, request: Value) -> String {
    world
        .agent_does("PrepareCashIn", key, request)
        .await
        .unwrap_err()
}

// Verifies: AGT-052, AGT-053, AGT-056, AGT-123, AGT-051.
// Example: AGT-052/a.
#[tokio::test]
async fn a_deposit_is_refused_where_a_rule_says_so() {
    let world = World::new().await;
    counter(&world);
    assert_eq!(refused(&world, 1, deposit(550)).await, "WLT-2069");
    // Nothing rests on a field that is left out, and nothing contradicts itself.
    let mut silent = deposit(500);
    silent.as_object_mut().unwrap().remove("payer");
    assert_eq!(refused(&world, 2, silent).await, "WLT-0002");
    let mut both = deposit(500);
    both["payerName"] = json!("A Payer");
    assert_eq!(refused(&world, 3, both).await, "WLT-0002");
    // Another person is recorded, below the threshold too.
    let mut half = deposit(600_000);
    half["payer"] = json!("AGENT_PAYER_OTHER");
    half["payerName"] = json!("A Payer");
    assert_eq!(refused(&world, 4, half.clone()).await, "WLT-0002");
    half["payerDocumentType"] = json!("passport");
    half["payerDocumentNumber"] = json!("X1");
    world
        .agent_does("PrepareCashIn", 21, half.clone())
        .await
        .unwrap();
    world.by_hand(&[format!(
        "INSERT INTO agents.stranger_deposit (party_id, allowed) VALUES ('{CUSTOMER}', false)"
    )]);
    half["amount"] = etb(100);
    assert_eq!(refused(&world, 5, half).await, "WLT-2059");
    // The own wallet of the agent, and that of a declared relative.
    world.outside.state().customer = Some(PartyId::parse(ME).unwrap());
    assert_eq!(refused(&world, 6, deposit(100)).await, "WLT-2060");
    world.outside.state().customer = Some(PartyId::parse(CUSTOMER).unwrap());
    world.outside.state().yes.insert("related");
    assert_eq!(refused(&world, 7, deposit(100)).await, "WLT-2060");
    let reported = world
        .outside
        .state()
        .calls
        .iter()
        .filter(|c| c.starts_with("report"))
        .count();
    assert_eq!(reported, 2);
    world.outside.state().yes.clear();
    world.outside.state().silent.insert("related");
    assert_eq!(refused(&world, 8, deposit(100)).await, "WLT-0010");
    world.outside.state().silent.clear();
    world.outside.state().customer = None;
    assert_eq!(refused(&world, 9, deposit(100)).await, "WLT-2058");
    let mut values = seed::values();
    values.lookups_per_hour = 10;
    world.outside.state().values = Some(values);
    let mut last = String::new();
    for key in 10..20 {
        last = refused(&world, key, deposit(100)).await;
    }
    assert_eq!(last, "WLT-0009");
}

// Verifies: AGT-054, AGT-055, AGT-068, AGT-090, AGT-092.
#[tokio::test]
async fn a_completed_deposit_is_counted_and_told_once() {
    let world = World::new().await;
    counter(&world);
    let failed = world
        .agent_does("PrepareCashIn", 1, deposit(300))
        .await
        .unwrap();
    ended(&world, &failed, false).await;
    assert_eq!(world.db.ask("SELECT count(*) FROM agents.cash_entry"), "0");
    let quote = world
        .agent_does("PrepareCashIn", 2, deposit(500))
        .await
        .unwrap();
    assert_eq!(quote["maskedName"].as_str().map(str::is_empty), Some(false));
    world
        .db
        .psql(
            "agents_write",
            &["UPDATE agents.cash_service SET amount_minor = 1"],
        )
        .unwrap_err();
    ended(&world, &quote, true).await;
    ended(&world, &quote, true).await;
    let sum = "SELECT concat(count(*), ':', sum(amount_minor)) FROM agents.cash_entry";
    assert_eq!(world.db.ask(sum), "1:500");
    let mut context = world.context();
    world.module.tend(&mut context, 50).await.unwrap();
    world.module.tend(&mut context, 50).await.unwrap();
    let told = world
        .outside
        .state()
        .calls
        .iter()
        .filter(|c| c.contains("CashDeposited"))
        .count();
    assert_eq!(told, 1);
}

pub(crate) const QUOTE_ROW: &str = "00000000-0000-4000-8000-0000000000aa";

/// A quoted service of the agent's outlet that waits for its end.
pub(crate) fn service_row(kind: &str) -> String {
    let outlet = seed::outlet(1);
    format!(
        "INSERT INTO agents.cash_service (quote_id, kind, outlet_id, agent_id, actor_id, \
         customer_id, currency, amount_minor, fee_minor, tax_minor, commission_minor, \
         commission_tax_minor, own_deal, identity_needed, created_at, business_date) VALUES \
         ('{QUOTE_ROW}', '{kind}', '{outlet}', '{ME}', '{ME}', '{CUSTOMER}', 'ETB', 500, 0, 0, \
         10, 1, false, false, '2026-12-01T09:15:04.120Z', '2026-12-01')"
    )
}
