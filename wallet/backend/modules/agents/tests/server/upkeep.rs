// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The release of the deposit, shifts at unbinding, reminders, notices, totals and loans.

use agents::{Kind, Narrowing};
use kit_contract::{Approval, Caller};
use kit_ids::{DeviceId, Instant};
use serde_json::json;

use crate::behaviour::network;
use crate::seed;
use crate::world::{ME, World};

async fn tended(world: &World) {
    let done = world.module.tend(&mut world.context(), 1).await;
    assert!(done.is_ok());
}

fn told(world: &World, what: &str) -> usize {
    let state = world.outside.state();
    state.calls.iter().filter(|c| c.contains(what)).count()
}

// Verifies: AGT-009, AGT-115.
#[tokio::test(flavor = "multi_thread")]
async fn a_deposit_is_released_once_and_not_while_money_is_owed() {
    let world = World::new().await;
    world.agent(ME, "approved");
    let wallet = seed::wallet(1);
    world.by_hand(&[format!(
        "UPDATE agents.agent SET deposit_wallet_id = '{wallet}', deposit_minor = 500, \
         deposit_currency = 'ETB', approved_at = now() - interval '61 days'"
    )]);
    let balance = wallet.to_string();
    world.outside.state().balances.insert(balance, 500);
    let release = format!("restrict {wallet} false");
    // Without two persons of the staff nothing is released and nothing paid.
    tended(&world).await;
    tended(&world).await;
    assert_eq!(told(&world, &release) + told(&world, "pay_out"), 0);
    let staff = World::ask(
        "Terminate",
        Caller::Staff,
        &[Approval::FourEyes, Approval::Reason],
    );
    let request = json!({"agentId": ME, "reasonCode": "requested"});
    world.send(staff, "Terminate", 1, request).await.unwrap();
    world.outside.state().yes.insert("owes");
    tended(&world).await;
    assert_eq!(told(&world, &release), 0);
    world.outside.state().yes.clear();
    world.outside.state().silent.insert("owes");
    assert!(world.module.tend(&mut world.context(), 1).await.is_err());
    assert_eq!(
        told(&world, &release),
        0,
        "no answer is no 'nothing is owed'"
    );
    world.outside.state().silent.clear();
    tended(&world).await;
    tended(&world).await;
    tended(&world).await;
    assert_eq!(told(&world, &release), 1);
    let paid = format!("pay_out {wallet} xac_01m8qedc00e008000000000001 500");
    assert_eq!(told(&world, &paid), 1);
    assert_eq!(told(&world, "close"), 1);
    let state = "SELECT state FROM agents.agent";
    assert_eq!(world.db.ask(state), "terminated");
    let again = "UPDATE agents.agent SET deposit_returned_at = NULL";
    assert!(world.as_module(again).is_err());
    world.agent(seed::OTHER_AGENT, "active");
    let early = "UPDATE agents.agent SET deposit_returned_at = now() WHERE state = 'active'";
    assert!(world.as_module(early).is_err());
}

// Verifies: AGT-026.
#[tokio::test(flavor = "multi_thread")]
async fn an_unbound_device_leaves_its_shift_for_counting() {
    let world = network().await;
    let open = |party: &str| {
        format!(
            "INSERT INTO agents.shift (outlet_id, party_id, device_id) \
             SELECT outlet_id, '{party}', device_id FROM agents.outlet_device \
             WHERE unbound_at IS NULL"
        )
    };
    let states = "SELECT string_agg(coalesce(close_state, 'open'), ',' ORDER BY opened_at) \
                  FROM agents.shift";
    world.by_hand(&[open(ME)]);
    let request = json!({"outletId": seed::outlet(1), "deviceId": seed::DEVICE,
        "action": "AGENT_DEVICE_ACTION_UNBIND"});
    let ask = World::ask("BindDevice", Caller::Agent, &[Approval::Approve]);
    world.send(ask, "BindDevice", 1, request).await.unwrap();
    assert_eq!(world.db.ask(states), "unconfirmed");
    world.by_hand(&seed::equip_rows(1)[..1]);
    world.by_hand(&[open(ME)]);
    let device = DeviceId::parse(seed::DEVICE).unwrap();
    let removed = world
        .module
        .device_removed(&mut world.context(), device)
        .await;
    assert!(removed.is_ok());
    assert_eq!(world.db.ask(states), "unconfirmed,unconfirmed");
    let reopen = "UPDATE agents.shift SET closed_at = NULL, close_state = NULL";
    assert!(world.as_module(reopen).is_err());
}

// Verifies: AGT-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_training_is_reminded_once_before_it_is_due() {
    let world = World::new().await;
    world.agent(ME, "active");
    let due = |days: u32| {
        format!("UPDATE agents.agent SET training_due_at = now() + interval '{days} days'")
    };
    world.by_hand(&[due(31)]);
    tended(&world).await;
    assert_eq!(told(&world, "TrainingDue"), 0);
    world.by_hand(&[due(29)]);
    world.outside.state().silent.insert("notify");
    assert!(world.module.tend(&mut world.context(), 1).await.is_err());
    world.outside.state().silent.clear();
    tended(&world).await;
    tended(&world).await;
    assert_eq!(told(&world, "TrainingDue"), 1);
}

// Verifies: AGT-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_class_narrows_only_after_the_agent_was_told_long_enough() {
    let world = network().await;
    let mut values = seed::values();
    values.narrowings = vec![Narrowing {
        class_code: "retail".to_owned(),
        services: vec![Kind::CashOut],
        from: Instant::from_unix_millis(1_600_000_000_000).unwrap(),
    }];
    world.outside.state().values = Some(values.clone());
    let update = async |key| {
        let request = json!({"outletId": seed::outlet(1),
            "services": ["AGENT_SERVICE_KIND_CASH_OUT"]});
        let ask = World::ask("UpdateOutlet", Caller::Agent, &[Approval::Approve]);
        world.send(ask, "UpdateOutlet", key, request).await
    };
    update(1).await.unwrap();
    tended(&world).await;
    let first = told(&world, "ClassNarrows");
    tended(&world).await;
    assert_eq!(
        (first, told(&world, "ClassNarrows")),
        (2, 2),
        "each agent once"
    );
    update(2).await.expect("within the notice time");
    values.class_notice_seconds = 0;
    world.outside.state().values = Some(values);
    assert_eq!(update(3).await.unwrap_err(), "WLT-2067");
}

// Verifies: AGT-012, AGT-036.
#[tokio::test(flavor = "multi_thread")]
async fn the_agent_above_sees_totals_of_the_day_and_a_loan_is_named_where_offered() {
    let world = network().await;
    let above = kit_contract::testing::OTHER_PERSON;
    let outlet = seed::outlet(1);
    world.by_hand(&[
        format!("UPDATE agents.agent SET super_agent_id = '{above}' WHERE party_id = '{ME}'"),
        format!(
            "INSERT INTO agents.float_flow (movement_id, outlet_id, at, net_minor) VALUES \
             ('mov_01m8qedc00e008000000000001', '{outlet}', now(), 700), \
             ('mov_01m8qedc00e008000000000002', '{outlet}', now(), -200)"
        ),
    ]);
    let see = World::ask("GetAgent", Caller::Agent, &[]).another();
    let view = world.send(see, "GetAgent", 1, json!({"agentId": ME})).await;
    let outlets = view.unwrap()["supervised"]["outlets"].clone();
    assert_eq!(outlets[0]["dayIn"]["minorUnits"], "700", "{outlets}");
    assert_eq!(outlets[0]["dayOut"]["minorUnits"], "200");
    assert!(outlets[1]["dayIn"].is_null(), "nothing recorded");
    let mut values = seed::values();
    values.float_loans = true;
    world.outside.state().values = Some(values);
    let ask = World::ask("GetFloat", Caller::Agent, &[]);
    let request = json!({"outletId": outlet});
    let float = world.send(ask, "GetFloat", 2, request).await.unwrap();
    let ways = float["ways"].to_string();
    assert!(ways.contains("AGENT_FLOAT_WAY_LOAN"), "{ways}");
}
