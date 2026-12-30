// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests of the national network.

use serde_json::json;
use transfers::*;

use crate::requests::{by, world};
use crate::world::*;

// Verifies: TRF-066 (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_network_makes_one_request_for_each_reference() {
    let world = world().await;
    let asked = NetworkRequest {
        reference: "net-1".to_owned(),
        payer_phone: phone(0),
        account: BankAccount {
            bank_code: "BANKA".to_owned(),
            number: "100200305".to_owned(),
        },
        amount: birr(500),
        note: None,
    };
    let mut context = world.context();
    for _ in 0..2 {
        world
            .module
            .network_request(&mut context, &asked)
            .await
            .unwrap();
    }
    assert_eq!(world.count("money_request"), 1);
    let id = world.db.ask("SELECT id FROM transfer.money_request");
    // Another account of the vault is never paid.
    let stored = world.around.state().accounts.clone();
    for account in world.around.state().accounts.values_mut() {
        account.number = "100200301".to_owned();
    }
    let mut pay = async |key| {
        let body = json!({"requestId": id, "answer": "TRANSFER_ANSWER_PAY",
            "source": {"walletId": wallet_id(1)}});
        let admitted = by::<op::AnswerRequest>(false, key);
        let module = &world.module;
        module
            .answer_request(&mut context, &admitted, request(body))
            .await
    };
    world.instant(2, true).await;
    assert_ne!(code(pay(3).await), "");
    assert_eq!(world.count("prepared"), 0);
    world.around.state().accounts = stored;
    let quote = pay(4).await.unwrap().quote.unwrap();
    assert_eq!(quote.movement_type.as_str(), "instant_out");
    let again = pay(4).await.unwrap().quote.unwrap();
    assert_eq!(again.quote_id, quote.quote_id);
    // One payment in preparation.
    assert_eq!(code(pay(5).await), "WLT-1831");
    assert_eq!(world.count("request_quote"), 1);
    for statement in [
        "UPDATE transfer.network_account SET value_hash = sha256('x')",
        "DELETE FROM transfer.network_account",
        "UPDATE transfer.money_request SET network_request_ref = 'net-2'",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
}
