// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on payments: changed content, two approvals, two cancels, refunds above what was
//! paid and requests of another partner.

use kit_contract::testing::PERSON;
use kit_ids::{MovementId, PartyId, PaymentRequestId, QuoteId};
use kit_money::{Currency, Money};
use marketplace::Submission;
use serde_json::{Value, json};

use crate::world::{World, id, said};

fn money(minor: i64) -> Value {
    json!({ "currencyCode": "XAF", "minorUnits": minor.to_string() })
}

fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

fn refused(code: &str) -> Result<Value, String> {
    Err(code.to_owned())
}

fn order(amount: i64, reference: &str) -> Value {
    json!({ "miniAppId": id("mna", "0a"), "amount": money(amount), "reference": reference })
}

async fn ask(world: &World, key: u32, amount: i64, reference: &str) -> Result<Value, String> {
    let request = order(amount, reference);
    world.partner_does("RequestPayment", key, request).await
}

async fn state(world: &World, request: &str) -> Value {
    let body = json!({ "requestId": request });
    world
        .partner_does("GetPaymentState", 90, body)
        .await
        .unwrap()
}

async fn prepare(world: &World, key: u32, request: &str) -> Result<Value, String> {
    let body = json!({ "requestId": request });
    world.customer_does("PreparePayment", key, body).await
}

async fn refund(world: &World, key: u32, request: &str, minor: i64) -> Result<Value, String> {
    let body = json!({ "requestId": request, "amount": money(minor) });
    world.partner_does("RefundPayment", key, body).await
}

fn movement(end: &str) -> MovementId {
    MovementId::parse(&id("mov", end)).unwrap()
}

async fn submit(world: &World, request: &str, end: &str, amount: i64) -> String {
    let paid = Submission {
        request: PaymentRequestId::parse(request).unwrap(),
        quote: QuoteId::parse(&id("qte", "0a")).unwrap(),
        movement: movement(end),
        payer: PartyId::parse(PERSON).unwrap(),
        amount: xaf(amount),
    };
    said(
        world
            .module
            .movement_submitted(&mut world.context(), &paid)
            .await,
    )
}

async fn finish(world: &World, end: &str, completed: bool) {
    let mut context = world.context();
    let done = world
        .module
        .movement_finished(&mut context, movement(end), completed, xaf(5));
    done.await.unwrap();
}

/// A request of 500 that the person reviews.
async fn reviewed() -> (World, String) {
    let world = World::new().await;
    world.with_limits(100_000);
    let request = ask(&world, 1, 500, "R-1").await.unwrap();
    let request = request["requestId"].as_str().unwrap().to_owned();
    let sheet = prepare(&world, 2, &request).await.unwrap();
    assert_eq!(sheet["total"], money(500));
    (world, request)
}

// Verifies: MKT-040, MKT-042.
// Example: MKT-040/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_reference_means_one_content() {
    let world = World::new().await;
    world.with_limits(100_000);
    let (one, two) = tokio::join!(ask(&world, 1, 100, "R-1"), ask(&world, 2, 100, "R-1"));
    assert_eq!(one.as_ref().unwrap(), two.as_ref().unwrap());
    assert_eq!(ask(&world, 3, 200, "R-1").await, refused("WLT-2207"));
    assert_eq!(ask(&world, 4, 100_001, "R-2").await, refused("WLT-2208"));
    let amounts = "SELECT string_agg(amount::text, ',') FROM market.payment_request";
    assert_eq!(world.one(amounts), "100");
}

// Verifies: MKT-041, MKT-042.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_customer_saw_cannot_be_changed() {
    let (world, request) = reviewed().await;
    for change in [
        "amount = 900",
        "currency = 'EUR'",
        "partner_id = partner_id, mini_app_id = 'x'",
        "reference = 'R-9'",
        "description_ref = 'x'",
        "refunded = 1",
        "state = 'paid'",
    ] {
        let statement = format!("UPDATE market.payment_request SET {change}");
        assert!(world.as_module(&statement).is_err(), "{change}");
    }
    assert_eq!(
        submit(&world, &request, "0a", 900).await,
        "Refused(WLT-2209 REQUEST_NOT_PAYABLE)"
    );
    assert_eq!(submit(&world, &request, "0a", 500).await, "ok");
}

// Verifies: MKT-043, MKT-045.
// Example: MKT-043/a. MKT-045/a.
#[tokio::test(flavor = "multi_thread")]
async fn one_request_gives_one_movement_and_is_paid_only_on_completion() {
    let (world, request) = reviewed().await;
    let (one, two) = tokio::join!(
        submit(&world, &request, "0a", 500),
        submit(&world, &request, "0b", 500)
    );
    assert_eq!(
        usize::from(one == "ok") + usize::from(two == "ok"),
        1,
        "{one} {two}"
    );
    let end = if one == "ok" { "0a" } else { "0b" };
    assert_eq!(submit(&world, &request, end, 500).await, "ok");
    let now = state(&world, &request).await;
    assert_eq!(now["state"], "MARKET_PAYMENT_STATE_PROCESSING");
    finish(&world, end, true).await;
    finish(&world, end, false).await;
    assert_eq!(
        state(&world, &request).await["state"],
        "MARKET_PAYMENT_STATE_PAID"
    );
    assert_eq!(prepare(&world, 3, &request).await, refused("WLT-2209"));
    let notices = world.others.said().notices.clone();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].1.word, "paid");
}

// Verifies: MKT-042, MKT-044.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_or_stopped_or_over_limit_request_cannot_be_paid() {
    let world = World::new().await;
    world.with_limits(100_000);
    let request = ask(&world, 1, 500, "R-1").await.unwrap();
    let request = request["requestId"].as_str().unwrap().to_owned();
    let body = json!({ "requestId": request });
    let (one, two) = tokio::join!(
        world.partner_does("CancelPayment", 2, body.clone()),
        world.partner_does("CancelPayment", 3, body.clone())
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert_eq!(prepare(&world, 4, &request).await, refused("WLT-2209"));

    let (world, request) = reviewed().await;
    world.stopped();
    assert_eq!(
        submit(&world, &request, "0a", 500).await,
        "Refused(WLT-2209 REQUEST_NOT_PAYABLE)"
    );
    let (world, request) = reviewed().await;
    world.seed(
        "market.partner",
        "UPDATE market.partner SET limit_day = 400",
    );
    assert_eq!(
        submit(&world, &request, "0a", 500).await,
        "Refused(WLT-2209 REQUEST_NOT_PAYABLE)"
    );
}

// Verifies: MKT-046.
// Example: MKT-046/a.
#[tokio::test(flavor = "multi_thread")]
async fn refunds_never_pass_what_was_paid() {
    let world = World::new().await;
    world.payments("paid");
    let request = id("req", "0a");
    refund(&world, 1, &request, 300).await.unwrap();
    assert_eq!(refund(&world, 2, &request, 250).await, refused("WLT-2231"));
    let (one, two) = tokio::join!(
        refund(&world, 3, &request, 200),
        refund(&world, 4, &request, 200)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let euro = json!({ "requestId": id("req", "0b"),
        "amount": { "currencyCode": "EUR", "minorUnits": "1" } });
    let done = world.partner_does("RefundPayment", 5, euro).await;
    assert_eq!(done, refused("WLT-2231"));
    world.as_second_partner();
    assert_eq!(
        refund(&world, 6, &id("req", "0b"), 1).await,
        refused("WLT-0004")
    );
    let body = json!({ "requestId": request });
    let done = world.partner_does("GetPaymentState", 7, body).await;
    assert_eq!(done, refused("WLT-0004"));
}

// Verifies: MKT-046.
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_without_cover_is_refused_and_one_without_an_answer_stays_held() {
    let world = World::new().await;
    world.payments("paid");
    let request = id("req", "0a");
    world.others.said().no_cover = true;
    assert_eq!(refund(&world, 1, &request, 500).await, refused("WLT-1003"));
    world.others.said().no_cover = false;
    world.others.said().engine_down = true;
    assert!(refund(&world, 2, &request, 500).await.is_err());
    world.others.said().engine_down = false;
    assert_eq!(refund(&world, 3, &request, 1).await, refused("WLT-2231"));
    let first = refund(&world, 2, &request, 500).await.unwrap();
    assert_eq!(refund(&world, 2, &request, 500).await.unwrap(), first);
    let held = "SELECT count(*) FROM market.refund WHERE state = 'asked'";
    assert_eq!(world.one(held), "1");
}
