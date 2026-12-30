// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Closing: what still ties a party, what is ended, and nothing new afterwards.

use kit_contract::Caller;
use kit_contract::shared::closure::{ClosureParticipant, op};
use kit_ids::MovementId;
use serde_json::json;

use crate::requests::{asking, create, world};
use crate::world::*;

async fn obligations(world: &World) -> Vec<String> {
    let mut context = world.context();
    let admitted = admitted::<op::ListObligations>(Caller::System, 1);
    let body = request(json!({ "partyId": ME }));
    let found = world
        .module
        .list_obligations(&mut context, &admitted, body)
        .await
        .unwrap();
    found
        .obligations
        .iter()
        .map(|o| o.action.as_str().to_owned())
        .collect()
}

async fn close(world: &World, key: u32) {
    let mut context = world.context();
    let admitted = admitted::<op::Close>(Caller::System, key);
    let body = json!({"partyId": ME, "closureId": "cas_01m8qedc00e008000000000001"});
    let done = world
        .module
        .close(&mut context, &admitted, request(body))
        .await;
    assert!(done.is_ok());
}

// Verifies: TRF-082 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_claim_is_listed_and_closing_ends_the_rest() {
    let world = world().await;
    assert_eq!(obligations(&world).await, Vec::<String>::new());
    let to = json!({"phone": phone(8)});
    let sent = world.prepare(1, payment(to, 30_000)).await.unwrap();
    let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
    let mut context = world.context();
    world
        .module
        .movement_waiting(&mut context, sent.quote.quote_id, movement)
        .await
        .unwrap();
    assert_eq!(obligations(&world).await, ["cancel_transfer"]);
    create(&world, 2, asking(2, 8_000)).await.unwrap();
    close(&world, 3).await;
    close(&world, 4).await;
    let left = "SELECT (SELECT count(*) FROM transfer.money_request WHERE state = 'open') \
         + (SELECT count(*) FROM transfer.payee WHERE state <> 'removed' \
            AND owner_party_id = 'ME')";
    assert_eq!(world.db.ask(&left.replace("ME", ME)), "0");
    // The claim stays: only its end removes it.
    assert_eq!(obligations(&world).await, ["cancel_transfer"]);
    assert_ne!(create(&world, 5, asking(2, 8_000)).await.err(), None);
    let new = format!(
        "INSERT INTO transfer.split (id, owner_party_id, total, currency, mode) \
         VALUES (gen_random_uuid(), '{ME}', 2, 'ETB', 'equal')"
    );
    assert_ne!(world.as_module(&new), "");
}
