// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A person who leaves: what is listed and what ends.

use kit_contract::shared::closure::{ClosureParticipant, OPERATIONS, op};
use kit_contract::testing::Ask;
use kit_contract::{Body, Wire, enter};
use serde_json::{Value, json};

use crate::outside::ME;
use crate::world::{World, money};

async fn closure(world: &World, name: &str, request: Value) -> Value {
    let operation = OPERATIONS.iter().find(|o| o.name == name).unwrap();
    let ask = Ask::by(operation, operation.access.first().unwrap());
    let call = ask.call().unwrap();
    let mut context = world.context();
    let body = Body::new(request);
    if name == "Close" {
        let (admitted, request) = enter::<op::Close>(&call, body).unwrap();
        let done = world.module.close(&mut context, &admitted, request).await;
        done.unwrap().write()
    } else {
        let (admitted, request) = enter::<op::ListObligations>(&call, body).unwrap();
        let done = world
            .module
            .list_obligations(&mut context, &admitted, request);
        done.await.unwrap().write()
    }
}

async fn owed(world: &World) -> Vec<String> {
    let written = closure(world, "ListObligations", json!({"partyId": ME})).await;
    let list = written["obligations"].as_array().cloned();
    let action = |o: &Value| o["action"].as_str().unwrap().to_owned();
    list.unwrap_or_default().iter().map(action).collect()
}

// Verifies: SAV-068.
#[tokio::test(flavor = "multi_thread")]
async fn closing_ends_rules_and_empty_goals_and_leaves_money_where_it_is() {
    let world = World::new().await;
    let (_, full) = world.goal(1, json!({})).await;
    world.goal(2, json!({"target": money(700)})).await;
    world.fill(&full, 50);
    assert_eq!(owed(&world).await, ["savings.PrepareWithdrawal"]);
    let request = json!({"partyId": ME, "closureId": "cas_01m8qedc00e008000000000001"});
    for _ in 0..2 {
        closure(&world, "Close", request.clone()).await;
    }
    let states = world
        .db
        .ask("SELECT string_agg(state, ',' ORDER BY state) FROM savings.goal");
    assert_eq!(states, "closed,open");
    assert_eq!(owed(&world).await, ["savings.PrepareWithdrawal"]);
}
