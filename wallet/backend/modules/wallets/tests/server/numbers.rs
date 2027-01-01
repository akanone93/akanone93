// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A wallet is found by its number, by another module only.

use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Door as _, Halted, Operation};
use kit_ids::PartyId;
use serde_json::{Value, json};
use wallets::OPERATIONS;

use crate::interface::{Real, door};
use crate::stage::PERSON;
use crate::world::World;

async fn list(door: &Real, caller: Caller, request: Value) -> Result<Vec<String>, String> {
    let operation = Operation::find(OPERATIONS, "List").unwrap();
    let ask = Ask::new(operation, caller).unwrap();
    match door
        .call(&ask.call().unwrap(), "List", Body::new(request))
        .await
    {
        Ok(answer) => {
            let answer: Value = answer.into_value();
            let rows = answer["wallets"].as_array().cloned().unwrap_or_default();
            let ids = rows
                .iter()
                .map(|row| row["id"].as_str().unwrap().to_owned());
            Ok(ids.collect())
        }
        Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
        Err(other) => Err(format!("{other:?}")),
    }
}

// Verifies: WAL-005, WAL-011 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn only_another_module_finds_a_wallet_by_its_number() {
    let world = World::new().await;
    let owner = PartyId::parse(PERSON).unwrap();
    let wallet = world.open(&world.main(1, owner)).await.unwrap();
    let number = world.db.ask("SELECT number FROM wallet.wallet");
    let door = door(world);
    let found = list(&door, Caller::System, json!({"number": number.trim()})).await;
    assert_eq!(found, Ok(vec![wallet.wallet_id.to_string()]));
    let none = list(&door, Caller::System, json!({"number": "1000000000"})).await;
    assert_eq!(none, Ok(Vec::new()));
    for caller in [Caller::Customer, Caller::Staff] {
        let refused = list(&door, caller, json!({"number": number.trim()})).await;
        assert_eq!(refused, Err("WLT-0002".to_owned()), "{caller:?}");
    }
    // A number beside another wish is no question that anybody means.
    let both = json!({"number": number.trim(), "partyId": PERSON});
    let refused = list(&door, Caller::System, both).await;
    assert_eq!(refused, Err("WLT-0002".to_owned()));
}
