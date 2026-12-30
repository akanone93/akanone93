// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of the payout account.

use kit_contract::Caller;
use serde_json::json;

use crate::world::{ME, World};

fn refs(world: &World) -> String {
    world
        .db
        .ask("SELECT count(payout_account_ref) FROM agents.agent")
}

// Verifies: GRD-014, AGT-011.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_ends_the_payout_account_and_no_answer_ends_nothing() {
    let world = World::new().await;
    world.agent(ME, "active");
    let request = json!({"destinationId": "dst1"});
    let other = World::ask("EndPayoutAccount", Caller::Agent, &[]).another();
    let refused = world
        .send(other, "EndPayoutAccount", 1, request.clone())
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");
    assert_eq!(world.outside.state().calls.len(), 0);

    world.outside.state().silent.insert("settlement");
    let refused = world
        .agent_does("EndPayoutAccount", 2, request.clone())
        .await;
    assert!(refused.is_err());
    assert_eq!(refs(&world), "1");
    world.outside.state().silent.clear();

    let first = world
        .agent_does("EndPayoutAccount", 2, request.clone())
        .await
        .unwrap();
    let second = world
        .agent_does("EndPayoutAccount", 2, request)
        .await
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(refs(&world), "0");
    assert_eq!(world.outside.state().calls.len(), 1);
    let other_content = world
        .agent_does("EndPayoutAccount", 2, json!({"destinationId": "dst2"}))
        .await;
    assert_eq!(other_content.unwrap_err(), "WLT-0007");
}
