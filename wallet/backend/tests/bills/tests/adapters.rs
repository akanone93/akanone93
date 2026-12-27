// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
//! What the adapter to `movement` carries, refuses and believes. The engine is not run here.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test may stop"
)]

use bills::{quoted_of, request_of, standing_of};
use kit_contract::Wire as _;
use kit_money::{Currency, Money};
use movement::{GetStateResponse, MovementEndpointKind, MovementQuote};
use payments::{MovementNews, PaymentSource, QuoteAsk, ShopRef};
use serde_json::{Value, json};

const WALLET: &str = "wal_01m8qedc00e008000000000001";
const PAYEE: &str = "xac_01m8qedc00e008000000000002";
const OTHER: &str = "xac_01m8qedc00e008000000000003";
const QUOTE: &str = "qte_01m8qedc00e008000000000004";

fn money(units: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), units)
}

fn amount(units: i64) -> Value {
    money(units).write()
}

fn ask(movement_type: &'static str) -> QuoteAsk {
    QuoteAsk {
        movement_type,
        source: PaymentSource::WalletId(WALLET.parse().unwrap()),
        biller_id: "bil_power".to_owned(),
        target_ref: "4471-22".to_owned(),
        purchase_id: "pur_1".to_owned(),
        amount: money(10_000),
        tip: None,
        shop: None,
    }
}

fn answer(payee: &str, units: i64) -> MovementQuote {
    MovementQuote::accept(json!({
        "quoteId": QUOTE, "movementType": "bill_payment",
        "source": {"kind": "MOVEMENT_ENDPOINT_KIND_WALLET", "reference": WALLET},
        "destination": {"kind": "MOVEMENT_ENDPOINT_KIND_BILLER", "reference": payee},
        "amountMode": "MOVEMENT_AMOUNT_MODE_SEND", "amount": amount(units), "received": amount(units),
        "charges": [{"code": "fee", "amount": amount(0), "payer": "MOVEMENT_PAYER_SOURCE"}],
        "total": amount(units),
        "arrivesFrom": "2026-12-01T09:15:04.120Z", "arrivesTo": "2026-12-01T09:15:04.120Z",
        "approvalLevel": "MOVEMENT_APPROVAL_LEVEL_APPROVE",
        "content": {"v": "1", "act": "payment_bill", "ref": QUOTE,
            "rows": [{"key": "to", "type": "text", "value": "Alpha Power"}],
            "until": "2099-01-01T00:00:00.000Z"},
        "serviceStep": false, "warnings": [], "versions": [],
        "expiresAt": "2099-01-01T00:00:00.000Z",
    }))
    .unwrap()
}

// Verifies: PMT-005.
#[test]
fn a_bill_goes_to_the_vault_entry_and_nothing_uncarried_is_sent() {
    let request = request_of(&ask("bill_payment"), PAYEE).unwrap();
    assert_eq!(request.destination.kind, MovementEndpointKind::Biller);
    assert_eq!(request.amount, ask("bill_payment").amount);
    assert!(request_of(&ask("merchant_payment"), PAYEE).is_err());
    let mut tipped = ask("bill_payment");
    tipped.tip = Some(tipped.amount);
    assert!(request_of(&tipped, PAYEE).is_err());
    let mut at_shop = ask("bill_payment");
    at_shop.shop = Some(ShopRef {
        shop_id: "sto_1".to_owned(),
        till_id: None,
        code_id: "qrc_1".to_owned(),
    });
    assert!(request_of(&at_shop, PAYEE).is_err());
}

// Verifies: PMT-005.
#[test]
fn a_quote_for_another_payee_or_amount_is_not_believed() {
    let asked = ask("bill_payment");
    let found = quoted_of(&asked, PAYEE, &answer(PAYEE, 10_000)).unwrap();
    assert_eq!(found.quote.write()["quoteId"], QUOTE);
    assert_eq!(found.quote.write()["approvalLevel"], "approve");
    assert_eq!(found.quote.write()["charges"][0]["payer"], "source");
    let row = &found.quote.write()["content"]["rows"][0];
    assert_eq!(row["value"], "Alpha Power");
    assert_eq!(row["type"], "text");
    assert!(quoted_of(&asked, PAYEE, &answer(OTHER, 10_000)).is_err());
    assert!(quoted_of(&asked, PAYEE, &answer(PAYEE, 10_001)).is_err());
    assert!(quoted_of(&ask("airtime_purchase"), PAYEE, &answer(PAYEE, 10_000)).is_err());
}

// Verifies: PMT-007.
#[test]
fn an_unknown_outcome_is_not_an_end() {
    let news = |state: &str, outcome: &str| {
        let answer = GetStateResponse::accept(json!({
            "standing": {"movementId": "mov_01m8qedc00e008000000000005",
                "state": format!("MOVEMENT_STATE_{state}"), "outcome": format!("MOVEMENT_OUTCOME_{outcome}")},
            "mayFollow": false,
        }));
        standing_of(&answer.unwrap()).movement.unwrap().1
    };
    assert_eq!(news("COMPLETED", "KNOWN"), MovementNews::Completed);
    assert_eq!(news("COMPLETED", "UNKNOWN"), MovementNews::Started);
    assert_eq!(news("FAILED", "UNKNOWN"), MovementNews::Started);
    assert_eq!(news("PENDING", "KNOWN"), MovementNews::Started);
    assert_eq!(news("EXPIRED", "KNOWN"), MovementNews::Expired);
}

// Verifies: PMT-020.
#[test]
fn what_is_confirmed_passes_through_payments_without_a_changed_byte() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../proofs/vectors/contents.json")).unwrap();
    let mut carried = 0;
    for vector in vectors.as_array().unwrap() {
        // The vectors write a quote reference that the contract refuses: give it one that is sound.
        let text = vector["text"].as_str().unwrap_or_default().replace(
            "qte_01jv0000000000000000000000",
            "qte_01m8qedc00e008000000000001",
        );
        let text = text.as_str();
        let signed: Value = serde_json::from_str(text).unwrap_or_default();
        let act = signed["act"].as_str().unwrap_or_default();
        // A quote of this module is named by its `qte_` reference and has no party.
        let quoted = signed["ref"]
            .as_str()
            .is_some_and(|r| r.starts_with("qte_"));
        if vector["expect"] != "ok"
            || !act.starts_with("payment")
            || !quoted
            || !signed["party"].is_null()
        {
            continue;
        }
        let mut moved = answer(PAYEE, 10_000).write();
        moved["content"] = signed.clone();
        let moved = MovementQuote::accept(moved).unwrap();
        let found = quoted_of(&ask("bill_payment"), PAYEE, &moved).unwrap();
        let shown = found.quote.write()["content"].take();
        let bytes = serde_json::to_string(&shown).unwrap();
        assert_eq!(bytes, text, "{}", vector["name"]);
        proofs::Content::read(bytes.as_bytes()).unwrap();
        carried += 1;
    }
    assert!(carried >= 2, "no vector of a payment was carried");
}
