// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A transfer that somebody without a wallet pays in cash: always to a number without one, and
//! always from the float of the outlet.

use kit_contract::{Caller, Wire};
use serde_json::{Value, json};
use transfers::*;

use crate::parts::AGENT;
use crate::world::*;

fn cash(receiver: u32, source: u32) -> Value {
    json!({"source": {"walletId": wallet_id(source)}, "amount": birr(30_000).write(),
        "receiver": {"phone": phone(receiver)}, "counter": {
            "outletId": "agt_01m8qedc00e008000000000001",
            "fix": {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
                "measuredAt": "2026-12-01T09:15:04.120Z", "source": "device"},
            "senderName": "A Sender", "senderDocumentType": "passport",
            "senderDocumentNumber": "X1"}})
}

async fn send(
    world: &World,
    caller: Caller,
    key: u32,
    value: Value,
) -> Result<PrepareResponse, kit_contract::Halt<TransferError>> {
    let mut context = world.context();
    let admitted = admitted::<op::Prepare>(caller, key);
    let sent = world
        .module
        .prepare(&mut context, &admitted, request(value));
    sent.await
}

// Verifies: AGT-082.
#[tokio::test]
async fn the_float_sends_to_a_number_without_a_wallet_and_the_outlet_records_it() {
    let world = World::new().await;
    let first = send(&world, Caller::Agent, 1, cash(9, 9)).await.unwrap();
    assert_eq!(first.quote.movement_type.as_str(), "claim_transfer");
    let again = send(&world, Caller::Agent, 1, cash(9, 9)).await.unwrap();
    assert_eq!(first.quote.quote_id, again.quote.quote_id);
    let state = world.around.state();
    let recorded = Some([30_000, 0, 0]);
    assert_eq!(state.served, [None, recorded, None, recorded]);
    let seats = state.asks.iter().filter_map(|ask| ask.counter.as_ref());
    assert!(seats.clone().count() == 2 && seats.clone().all(|s| s.agent.to_string() == AGENT));
    drop(state);
    let owner = world
        .db
        .ask("SELECT DISTINCT party_id FROM transfer.prepared");
    assert_eq!(owner, AGENT);
}

// Verifies: AGT-082.
#[tokio::test]
async fn a_receiver_with_a_wallet_another_source_and_any_other_kind_are_refused() {
    let world = World::new().await;
    let refused = async |caller, key, value| code(send(&world, caller, key, value).await);
    // Whoever has a wallet gets a cash-in to it.
    assert_eq!(refused(Caller::Agent, 1, cash(2, 9)).await, "WLT-0002");
    assert_eq!(refused(Caller::Agent, 2, cash(9, 1)).await, "WLT-0002");
    let mut more = cash(9, 9);
    let fields = more.as_object_mut().unwrap();
    fields.insert("name".to_owned(), json!("Abeba Bekele"));
    assert_eq!(refused(Caller::Agent, 3, more).await, "WLT-0002");
    let mut wallet = cash(9, 9);
    let fields = wallet.as_object_mut().unwrap();
    fields.insert("receiver".to_owned(), json!({"ownWalletId": wallet_id(2)}));
    assert_eq!(refused(Caller::Agent, 4, wallet).await, "WLT-0002");
    let mut alone = cash(9, 9);
    alone.as_object_mut().unwrap().remove("counter");
    assert_eq!(refused(Caller::Agent, 5, alone).await, "WLT-0002");
    // A customer stands at no outlet.
    assert_eq!(refused(Caller::Customer, 6, cash(9, 1)).await, "WLT-0004");
    assert_eq!(world.around.state().asks.len(), 0);
}
