// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers abroad: only open corridors with all data, a partner that is not believed
//! blindly, and money that comes back once.

#![allow(
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::Wire;
use kit_ids::{MovementId, QuoteId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};
use transfers::*;

use crate::requests::{by, moved};
use crate::world::*;

pub(crate) const SENT: &str = "mov_01m8qedc00e008000000000001";

fn order() -> Value {
    json!({"source": {"walletId": wallet_id(1)}, "amount": birr(50_000).write(),
        "abroad": {"country": "XA", "method": "account", "purposeCode": "family",
            "relationCode": "parent", "sourceOfFundsCode": "salary",
            "fields": [{"code": "payee.name", "value": "A Receiver"}]}})
}

pub(crate) fn report(status: RemitStatus, amount: Money) -> RemitReport {
    RemitReport {
        movement_id: SENT.to_owned(),
        partner_ref: "order-1".to_owned(),
        amount,
        status,
    }
}

pub(crate) async fn told(world: &World, report: RemitReport) -> bool {
    let mut context = world.context();
    let done = world
        .module
        .remittance_reported(&mut context, &report)
        .await;
    done.unwrap()
}

pub(crate) async fn cancel(
    world: &World,
    other: bool,
    key: u32,
) -> Result<TransferRemittanceState, String> {
    let mut context = world.context();
    let admitted = by::<op::CancelRemittance>(other, key);
    let body = json!({"movementId": SENT});
    let done = world
        .module
        .cancel_remittance(&mut context, &admitted, request(body))
        .await;
    done.map(|d| d.remittance.state)
        .map_err(|halt| code::<(), _>(Err(halt)))
}

/// A transfer abroad that the partner has accepted; the amount that the receiver gets.
pub(crate) async fn sent(world: &World) -> (QuoteId, Money) {
    let done = world.prepare(1, order()).await.unwrap();
    assert_eq!(done.quote.movement_type.as_str(), "remit_out");
    moved(world, done.quote.quote_id, 1, "created").await;
    let got = done.quote.received;
    assert!(told(world, report(RemitStatus::Sent, got)).await);
    (done.quote.quote_id, got)
}

// Verifies: TRF-030, TRF-031 (C).
#[tokio::test(flavor = "multi_thread")]
async fn only_an_open_corridor_with_all_data_is_quoted() {
    let world = World::new().await;
    let mut key = 10;
    for (place, value, refusal) in [
        ("/abroad/country", json!("XB"), "WLT-1810"),
        ("/abroad/method", json!("wallet"), "WLT-1810"),
        ("/amount", birr(100_001).write(), "WLT-1810"),
        ("/abroad/fields", json!([]), "WLT-1811"),
        ("/abroad/fields/0/value", json!("  "), "WLT-1811"),
    ] {
        let mut body = order();
        *body.pointer_mut(place).unwrap() = value;
        key += 1;
        assert_eq!(code(world.prepare(key, body).await), refusal, "{place}");
    }
    for field in ["purposeCode", "relationCode", "sourceOfFundsCode"] {
        let mut body = order();
        body["abroad"].as_object_mut().unwrap().remove(field);
        key += 1;
        assert_eq!(code(world.prepare(key, body).await), "WLT-1811", "{field}");
    }
    world.around.state().corridor_open = false;
    assert_eq!(code(world.prepare(4, order()).await), "WLT-1810");
    // movement does not carry the type yet: its refusal, and nothing stays.
    world.around.state().corridor_open = true;
    world.around.state().engine = Engine::OnlyWallets;
    assert_ne!(code(world.prepare(5, order()).await), "");
    assert_eq!(world.count("remit_quote"), 0);
    assert_eq!(world.count("prepared"), 0);
}

// Verifies: TRF-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_item_of_sender_or_receiver_is_named() {
    let world = World::new().await;
    let items = ["payee.name", "payee.town", "payer.town", "payer.birth_date"];
    world.around.state().corridor_items = items.map(str::to_owned).to_vec();
    // The sender types only what concerns the receiver.
    let shown = world.corridors(1).await;
    assert_eq!(
        shown["corridors"][0]["required"],
        json!(["payee.name", "payee.town"])
    );
    let refused = naming(world.prepare(2, order()).await);
    assert_eq!(refused, ("WLT-1811".to_owned(), vec!["payee.town"]));
    let mut body = order();
    body["abroad"]["fields"] = json!([]);
    for field in ["purposeCode", "relationCode", "sourceOfFundsCode"] {
        body["abroad"].as_object_mut().unwrap().remove(field);
    }
    world.around.state().sender_lacks = vec!["payer.town".to_owned()];
    let all = [
        "payee.name",
        "payee.town",
        "payer.town",
        "purpose_code",
        "relation_code",
        "source_of_funds_code",
    ];
    assert_eq!(
        naming(world.prepare(3, body).await),
        ("WLT-1811".to_owned(), all.to_vec())
    );
    // Data of the sender never come from a typed field, whatever is typed there.
    let mut body = order();
    body["abroad"]["fields"] = json!([{"code": "payee.name", "value": "A Receiver"},
        {"code": "payee.town", "value": "A Town"}, {"code": "payer.town", "value": "Mine"}]);
    assert_eq!(code(world.prepare(4, body.clone()).await), "WLT-0002");
    body["abroad"]["fields"].as_array_mut().unwrap().pop();
    assert_eq!(
        naming(world.prepare(5, body.clone()).await).1,
        ["payer.town"]
    );
    // An item that only the partner knows is never repeated in a refusal.
    world
        .around
        .state()
        .corridor_items
        .push("mother's name".to_owned());
    assert_eq!(
        naming(world.prepare(6, body.clone()).await).1,
        ["fields", "payer.town"]
    );
    world.around.state().corridor_items.pop();
    world.around.state().sender_lacks.clear();
    assert_eq!(code(world.prepare(7, body).await), "");
    assert_eq!(world.count("remit_quote"), 1);
}

// Verifies: TRF-034, TRF-035, TRF-036.
// Example: TRF-035/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn money_comes_back_once_and_never_after_it_was_collected() {
    let world = World::new().await;
    let (_, got) = sent(&world).await;
    let less = Money::new(got.currency(), got.minor_units() - 1);
    let other = Money::new(Currency::parse("ETB").unwrap(), got.minor_units());
    for wrong in [less, other] {
        assert!(!told(&world, report(RemitStatus::PaidOut, wrong)).await);
    }
    assert_eq!(cancel(&world, true, 2).await.unwrap_err(), "WLT-0004");
    // No clear answer: the request stands and is asked about again.
    let state = cancel(&world, false, 3).await.unwrap();
    assert_eq!(state, TransferRemittanceState::CancelRequested);
    assert_eq!(cancel(&world, false, 3).await.unwrap(), state);
    world.around.state().partner = Some(report(RemitStatus::Returned, got));
    let mut context = world.context();
    let asked = by::<op::GetRemittance>(false, 4);
    let body = json!({"movementId": SENT});
    let read = world
        .module
        .get_remittance(&mut context, &asked, request(body))
        .await
        .unwrap()
        .remittance;
    assert_eq!(read.state, TransferRemittanceState::Returned);
    assert!(read.pickup_code.is_none());
    assert!(told(&world, report(RemitStatus::Returned, got)).await);
    assert!(!told(&world, report(RemitStatus::PaidOut, got)).await);
    for statement in [
        "UPDATE transfer.remittance SET state = 'paid_out'",
        "UPDATE transfer.remittance SET state = 'sent'",
        "UPDATE transfer.remittance SET partner_ref = 'x'",
        "UPDATE transfer.remit_quote SET received = 1",
        "DELETE FROM transfer.remittance",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
}

// Verifies: TRF-035.
// Example: TRF-035/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_returned_transfer_is_credited_once_with_the_amount_of_its_rule() {
    let world = World::new().await;
    world.around.state().rules.return_at_original_rate = true;
    let (_, got) = sent(&world).await;
    let insert = |amount: u32| {
        format!(
            "INSERT INTO transfer.remit_return (movement_id, return_movement_id, amount, \
             currency) VALUES ('{SENT}', 'mov_01m8qedc00e008000000000088', {amount}, 'ETB')"
        )
    };
    // Not returned yet.
    assert_ne!(world.as_module(&insert(50_000)), "");
    world.around.state().returns = Returns::NotBuilt;
    assert!(told(&world, report(RemitStatus::Returned, got)).await);
    assert_eq!(world.count("remit_return"), 0);
    assert_ne!(world.as_module(&insert(49_999)), "");
    let mut context = world.context();
    world.around.state().returns = Returns::Less;
    let refused = world.module.credit_returns(&mut context, "", 10).await;
    assert!(refused.is_err());
    assert_eq!(world.count("remit_return"), 0);
    world.around.state().returns = Returns::Sent;
    assert!(told(&world, report(RemitStatus::Returned, got)).await);
    assert!(told(&world, report(RemitStatus::Returned, got)).await);
    let seen = world.module.credit_returns(&mut context, "", 10).await;
    assert_eq!(seen.unwrap(), None);
    let stored = world
        .db
        .ask("SELECT count(*) || ' ' || sum(amount) FROM transfer.remit_return");
    assert_eq!(stored, "1 50000");
    assert_ne!(world.as_module("DELETE FROM transfer.remit_return"), "");
}

// Verifies: TRF-034 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_cancellation_at_the_moment_of_the_payout_keeps_the_payout() {
    let world = World::new().await;
    let (quote, got) = sent(&world).await;
    let linked = MovementId::parse(SENT).unwrap();
    let mut context = world.context();
    let again = world
        .module
        .movement_created(&mut context, quote, linked)
        .await;
    again.unwrap();
    world.around.state().cancels = CancelOutcome::PaidOut;
    assert_eq!(cancel(&world, false, 2).await.unwrap_err(), "WLT-1812");
    assert!(!told(&world, report(RemitStatus::Returned, got)).await);
    assert_eq!(cancel(&world, false, 3).await.unwrap_err(), "WLT-1812");
    assert_eq!(
        world.db.ask("SELECT state FROM transfer.remittance"),
        "paid_out"
    );
}

// Verifies: TRF-085 (C).
// Example: TRF-085/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_law_asks_for_more_than_the_partner_abroad() {
    let world = World::new().await;
    world.around.state().corridor_items = vec!["payee.name".to_owned()];
    let rule = "cross_border:any:payer.name+payer.account+payer.town+payee.name+payee.town";
    world.around.state().party_data = vec![PartyData::parse(rule).unwrap()];
    let shown = world.corridors(1).await;
    assert_eq!(
        shown["corridors"][0]["required"],
        json!(["payee.name", "payee.town"])
    );
    let lacking = naming(world.prepare(2, order()).await);
    assert_eq!(lacking, ("WLT-1811".to_owned(), vec!["payee.town"]));
    assert_eq!(world.count("prepared"), 0);
    let mut body = order();
    body["abroad"]["fields"] = json!([{"code": "payee.name", "value": "A Receiver"},
        {"code": "payee.town", "value": "A Town"}]);
    world.around.state().sender_lacks = vec!["payer.town".to_owned()];
    let lacking = naming(world.prepare(3, body.clone()).await);
    assert_eq!(lacking.1, ["payer.town"]);
    world.around.state().sender_lacks.clear();
    assert_eq!(code(world.prepare(4, body).await), "");
}
