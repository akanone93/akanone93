// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers abroad: only open corridors with all data, a partner that is not believed
//! blindly, and money that comes back once.

#![allow(
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::{Halted, Wire};
use kit_errors::Value as Told;
use kit_ids::{MovementId, QuoteId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};
use transfers::*;

use crate::requests::{by, moved};
use crate::world::*;

const SENT: &str = "mov_01m8qedc00e008000000000001";

fn order() -> Value {
    json!({"source": {"walletId": wallet_id(1)}, "amount": birr(50_000).write(),
        "abroad": {"country": "XA", "method": "account", "purposeCode": "family",
            "relationCode": "parent", "sourceOfFundsCode": "salary",
            "fields": [{"code": "receiver_name", "value": "A Receiver"}]}})
}

fn report(status: RemitStatus, amount: Money) -> RemitReport {
    RemitReport {
        movement_id: SENT.to_owned(),
        partner_ref: "order-1".to_owned(),
        amount,
        status,
    }
}

async fn told(world: &World, report: RemitReport) -> bool {
    let mut context = world.context();
    let done = world
        .module
        .remittance_reported(&mut context, &report)
        .await;
    done.unwrap()
}

async fn cancel(world: &World, other: bool, key: u32) -> Result<TransferRemittanceState, String> {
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
async fn sent(world: &World) -> (QuoteId, Money) {
    let done = world.prepare(1, order()).await.unwrap();
    assert_eq!(done.quote.movement_type.as_str(), "remit_out");
    moved(world, done.quote.quote_id, 1, "created").await;
    let got = done.quote.received;
    assert!(told(world, report(RemitStatus::Sent, got)).await);
    (done.quote.quote_id, got)
}

/// The code of a refusal and the field that it names.
fn missing<T>(outcome: Result<T, impl Into<Halted>>) -> (String, String) {
    let Err(Halted::Refused(refused)) = outcome.map_err(Into::into) else {
        return (String::new(), String::new());
    };
    let named = refused.failure.values().first().map(|(_, value)| value);
    let named = match named {
        Some(Told::Field(field)) => (*field).to_owned(),
        _ => String::new(),
    };
    (refused.failure.code().to_string(), named)
}

// Verifies: TRF-030, TRF-031.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_open_corridor_with_all_data_is_quoted() {
    let world = World::new().await;
    let mut key = 10;
    for (place, value, refusal) in [
        ("/abroad/country", json!("XB"), "WLT-1810"),
        ("/abroad/method", json!("wallet"), "WLT-1810"),
        ("/amount", birr(100_001).write(), "WLT-1810"),
        ("/abroad/fields", json!([]), "WLT-0002"),
        ("/abroad/fields/0/value", json!("  "), "WLT-0002"),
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
        let told = missing(world.prepare(key, body).await);
        let path = format!("abroad.{field}");
        assert_eq!(told, ("WLT-0002".to_owned(), path), "{field}");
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

// Verifies: TRF-034, TRF-035, TRF-036.
// Example: TRF-035/a.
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
// Example: TRF-035/a.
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

// Verifies: TRF-034.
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
