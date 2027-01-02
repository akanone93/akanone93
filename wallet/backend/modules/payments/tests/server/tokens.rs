// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes for prepaid: the token that comes late, never or twice, who may read it, where it
//! never appears, and how often it is sent again.

use std::sync::atomic::Ordering;

use kit_contract::{Caller, Code, Wire};
use kit_ids::MovementId;
use payments::{
    BillerPayment, GetTokenRequest, GetTokenResponse, IssuedToken, MovementNews, MovementSeen,
    PaymentApi, PaymentBiller, PaymentDeduction, PaymentError, PaymentTokenState,
    PrepareBillRequest, SendTokenRequest, op,
};
use serde_json::json;

use crate::bills::{check, refused};
use crate::stubs::{biller, money};
use crate::world::World;

pub(crate) const TOKEN: &str = "5550-1111-2222-3333-4444";
const OTHER: &str = "9990-1111-2222-3333-4444";
pub(crate) const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

/// A world with a prepaid biller and one completed purchase of it; its ID.
pub(crate) async fn paid() -> (World, String) {
    let world = World::new().await;
    let mut power = biller("power", "Power");
    let mut shown = power.shown.write();
    shown["kind"] = json!("PAYMENT_KIND_PREPAID");
    shown["returnsToken"] = json!(true);
    shown["readsBill"] = json!(false);
    power.shown = PaymentBiller::accept(shown).unwrap();
    world.stub.set(|s| s.billers = vec![power]);
    let mut ctx = world.context();
    assert!(world.module.refresh_catalogue(&mut ctx).await.unwrap());
    let id = world.db.ask("SELECT id FROM payment.biller");
    let lookup = check(&world, &id, "12345678").await.unwrap().bill.lookup_id;
    let value = json!({"lookupId": lookup.as_str(), "amount": money(900).write(),
        "source": {"walletId": "wal_01m8qedc00e008000000000001"}});
    let request = PrepareBillRequest::accept(value).unwrap();
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    let prepared = world
        .module
        .prepare_bill(&mut ctx, &admitted, request)
        .await;
    let prepared = prepared.map_err(|e| format!("{e:?}")).unwrap();
    let seen = MovementSeen {
        quote_id: prepared.quote.quote_id,
        movement_id: MovementId::parse(MOVEMENT).unwrap(),
        movement_type: "prepaid_purchase".to_owned(),
        amount: money(900),
        source_party: None,
        news: MovementNews::Completed,
    };
    world
        .module
        .movement_event(&mut ctx, seen.clone())
        .await
        .unwrap();
    world.module.movement_event(&mut ctx, seen).await.unwrap();
    (world, prepared.purchase_id.as_str().to_owned())
}

pub(crate) fn gives(world: &World, token: &str) {
    let issued = IssuedToken {
        token: token.to_owned(),
        units: Some(("45.5".to_owned(), "kwh".to_owned())),
        deductions: vec![PaymentDeduction {
            code: Code::parse("debt").unwrap(),
            amount: money(100),
        }],
    };
    let payment = BillerPayment {
        movement_id: MOVEMENT.to_owned(),
        biller_ref: Some("ref-1".to_owned()),
        official_receipt_no: None,
        token: Some(issued),
    };
    world
        .stub
        .set(|s| s.payments.insert(MOVEMENT.to_owned(), payment));
}

/// Makes the next question due and asks it.
pub(crate) async fn collect(world: &World) {
    world.age(
        "payment.purchase",
        "UPDATE payment.purchase SET next_ask_at = now() WHERE state = 'succeeded'",
    );
    let mut ctx = world.context();
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
}

fn passed(world: &World, interval: &str) {
    world.age(
        "payment.purchase",
        &format!("UPDATE payment.purchase SET paid_at = paid_at - interval '{interval}'"),
    );
}

pub(crate) async fn read(
    world: &World,
    caller: Caller,
    another: bool,
    purchase: &str,
) -> Result<GetTokenResponse, String> {
    let mut ctx = world.context();
    let admitted = if another {
        world.other::<op::GetToken>()
    } else {
        world.call::<op::GetToken>(caller)
    };
    let request = GetTokenRequest::accept(json!({"purchaseId": purchase})).unwrap();
    let answer = world.module.get_token(&mut ctx, &admitted, request).await;
    answer.map_err(|e| format!("{e:?}"))
}

pub(crate) async fn resend(
    world: &World,
    admitted: &kit_contract::Admitted<op::SendToken>,
    purchase: &str,
) -> Result<u32, String> {
    let mut ctx = world.context();
    let request = SendTokenRequest::accept(json!({"purchaseId": purchase})).unwrap();
    let answer = world.module.send_token(&mut ctx, admitted, request).await;
    answer.map(|a| a.resends_left).map_err(|e| format!("{e:?}"))
}

pub(crate) async fn again(world: &World, purchase: &str) -> Result<u32, String> {
    let admitted = world.call::<op::SendToken>(Caller::Customer);
    resend(world, &admitted, purchase).await
}

pub(crate) fn events(world: &World, kind: &str) -> String {
    let strange = world.db.ask(
        "SELECT count(*) FROM payment.kit_outbox AS o JOIN payment.purchase AS p \
         ON p.id::text = o.data::jsonb->>'purchaseId' WHERE o.kind LIKE 'payment.token%' \
         AND o.data::jsonb->>'partyId' IS DISTINCT FROM p.party_id",
    );
    assert_eq!(
        strange, "0",
        "an event without the customer of its purchase"
    );
    world.db.ask(&format!(
        "SELECT count(*) FROM payment.kit_outbox WHERE position('{kind}' in kit_outbox::text) > 0"
    ))
}

/// The token stands nowhere in the clear.
fn hidden(world: &World, token: &str) {
    let all = world.db.ask(
        "SELECT concat((SELECT string_agg(t::text, '') FROM payment.kit_outbox t), \
         (SELECT string_agg(t::text, '') FROM payment.request_key t), \
         (SELECT string_agg(t::text, '') FROM payment.purchase t), \
         (SELECT string_agg(concat(units, unit, deductions, \
          encode(sealed, 'escape')), '') FROM payment.token))",
    );
    assert!(!all.contains(token));
    let alerts = world.stub.set(|s| s.alerts.concat());
    assert!(!alerts.contains(token));
}

// Verifies: PMT-026, PMT-030, PMT-031, PMT-033, PMT-036.
// Example: PMT-031/a (C).
#[tokio::test]
async fn a_token_that_comes_late_is_fetched_once_and_nothing_is_paid_again() {
    let (world, purchase) = paid().await;
    collect(&world).await;
    let waiting = read(&world, Caller::Customer, false, &purchase)
        .await
        .unwrap();
    assert_eq!(waiting.state, PaymentTokenState::Awaited);
    assert!(waiting.token.is_none());
    let early = again(&world, &purchase).await.unwrap_err();
    assert_eq!(early, refused(PaymentError::TokenNotReady));
    gives(&world, TOKEN);
    collect(&world).await;
    collect(&world).await;
    let ready = read(&world, Caller::Customer, false, &purchase)
        .await
        .unwrap();
    assert_eq!(ready.state, PaymentTokenState::Ready);
    assert_eq!(ready.token.unwrap().as_str(), TOKEN);
    assert_eq!(ready.deductions.len(), 1);
    let sent = world.stub.set(|s| s.sent.clone());
    let owner = world
        .db
        .ask("SELECT DISTINCT party_id FROM payment.purchase");
    assert_eq!(sent, [(owner, TOKEN.to_owned())]);
    assert_eq!(events(&world, "tokenReady"), "1");
    assert_eq!(events(&world, "billPaid"), "1");
    let kept_ref = world
        .db
        .ask("SELECT string_agg(biller_ref, ',') FROM payment.purchase");
    assert_eq!(kept_ref, "ref-1");
    let again = "UPDATE payment.purchase SET biller_ref = 'ref-2' WHERE biller_ref = 'ref-1'";
    assert!(world.by_hand(again).is_err(), "stored once");
    assert_eq!(world.stub.set(|s| s.asks.len()), 1, "no second payment");
    hidden(&world, TOKEN);
    // A second, other token for the same payment is not taken.
    gives(&world, OTHER);
    collect(&world).await;
    let kept = read(&world, Caller::Staff, false, &purchase).await.unwrap();
    assert_eq!(kept.token.unwrap().as_str(), TOKEN);
    assert_eq!(world.stub.set(|s| s.alerts.clone()), ["biller_two_tokens"]);
    assert!(
        read(&world, Caller::Customer, true, &purchase)
            .await
            .is_err()
    );
    let theirs = world.other::<op::SendToken>();
    assert!(resend(&world, &theirs, &purchase).await.is_err());
}

// Verifies: PMT-032.
// Example: PMT-032/a (F).
#[tokio::test]
async fn a_token_that_does_not_come_is_missed_and_asked_for_daily() {
    let (world, purchase) = paid().await;
    passed(&world, "29 minutes");
    collect(&world).await;
    assert_eq!(events(&world, "tokenMissing"), "0");
    passed(&world, "2 minutes");
    collect(&world).await;
    collect(&world).await;
    let missed = read(&world, Caller::Customer, false, &purchase)
        .await
        .unwrap();
    assert_eq!(missed.state, PaymentTokenState::Missing);
    assert_eq!(events(&world, "tokenMissing"), "1");
    let late = world.stub.set(|s| s.late.clone());
    assert_eq!(late, std::slice::from_ref(&purchase));
    let next = "SELECT next_ask_at - now() > interval '23 hours' FROM payment.purchase";
    assert_eq!(world.db.ask(next), "t");
    gives(&world, TOKEN);
    collect(&world).await;
    let ready = read(&world, Caller::Customer, false, &purchase)
        .await
        .unwrap();
    assert_eq!(ready.token.unwrap().as_str(), TOKEN);
}

// Verifies: PMT-034.
// Example: PMT-034/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_token_is_sent_again_only_so_often() {
    let (world, purchase) = paid().await;
    world.stub.rules.lock().unwrap().resends_per_day = 3;
    gives(&world, TOKEN);
    world.stub.mute.store(true, Ordering::Relaxed);
    collect(&world).await;
    assert!(world.stub.set(|s| s.sent.is_empty()));
    world.stub.mute.store(false, Ordering::Relaxed);
    collect(&world).await;
    assert_eq!(world.stub.set(|s| s.sent.len()), 1, "tried again");
    let key = world.key();
    let same = World::keyed::<op::SendToken>(Caller::Customer, key.clone(), false);
    assert_eq!(resend(&world, &same, &purchase).await.unwrap(), 2);
    let same = World::keyed::<op::SendToken>(Caller::Customer, key, false);
    assert_eq!(resend(&world, &same, &purchase).await.unwrap(), 2);
    assert_eq!(again(&world, &purchase).await.unwrap(), 1);
    let (one, two) = tokio::join!(again(&world, &purchase), again(&world, &purchase));
    assert_eq!(one.is_ok(), two.is_err(), "one of two");
    let limited = refused(PaymentError::ResendLimit);
    assert_eq!(again(&world, &purchase).await.unwrap_err(), limited);
    assert_eq!(world.stub.set(|s| s.sent.len()), 4);
}

// Verifies: PMT-033, PMT-036 (S).
#[tokio::test]
async fn the_database_keeps_a_token_until_its_time_and_not_longer() {
    let (world, purchase) = paid().await;
    gives(&world, TOKEN);
    collect(&world).await;
    for statement in [
        "UPDATE payment.token SET sealed = NULL",
        "UPDATE payment.token SET state = 'awaited'",
        "UPDATE payment.token SET sealed = decode(repeat('00', 40), 'hex')",
        "UPDATE payment.token SET delete_after = now()",
        "DELETE FROM payment.token",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
    world.age(
        "payment.token",
        "UPDATE payment.token SET delete_after = now() - interval '1 second'",
    );
    collect(&world).await;
    let kept = read(&world, Caller::Customer, false, &purchase)
        .await
        .unwrap();
    assert!(kept.token.is_none());
    assert_eq!(kept.unit.unwrap().as_str(), "kwh");
}
