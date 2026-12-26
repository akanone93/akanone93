// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Coupons: single codes, guessing, the review sheet, the limits of uses and the discount.

use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_ids::{PaymentRequestId, QuoteId};
use marketplace::{RewardKind, Submission};
use serde_json::{Value, json};

use crate::offers::{completed, coupon_terms, movement, xaf};
use crate::world::{World, id};

async fn prepare(world: &World, key: u32, end: &str, code: &str) -> Result<Value, String> {
    let request = json!({ "requestId": id("req", end), "couponCode": code });
    world.customer_does("PreparePayment", key, request).await
}

async fn submit(world: &World, end: &str, n: u64, amount: i64) -> Result<(), String> {
    let paid = Submission {
        request: PaymentRequestId::parse(&id("req", end)).unwrap(),
        quote: QuoteId::parse(&id("qte", "0a")).unwrap(),
        movement: movement(n),
        payer: kit_ids::PartyId::parse(PERSON).unwrap(),
        amount: xaf(amount),
    };
    let mut context = world.context();
    let done = world.module.movement_submitted(&mut context, &paid).await;
    done.map_err(|fault| format!("{fault:?}"))
}

fn uses(world: &World) -> String {
    world.one(
        "SELECT o.used || ' ' || o.reserved || ' ' || c.uses_left FROM market.coupon AS c
         JOIN market.offer AS o ON o.id = c.offer_id",
    )
}

// Verifies: MKT-090, MKT-091, MKT-092. Example: MKT-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_single_code_is_of_one_person_and_guessing_is_stopped() {
    let world = World::new().await;
    world.payments("open");
    world.offer(1, "offer.single", coupon_terms(None)).await;
    world.completes(&completed(1, 200)).await;
    world.completes(&completed(1, 200)).await;
    let codes = world.others.said().codes.clone();
    assert_eq!(codes.len(), 2);
    assert_eq!(codes[0], codes[1], "one code, told again");
    let code = codes[0].2.clone();
    assert!(code.len() >= 10);
    let stored = world.one("SELECT string_agg(code_hash, ' ') FROM market.coupon");
    assert_eq!(stored.len(), 64);
    assert!(!stored.contains(&code));
    // The code of somebody else does not work.
    world.seed(
        "market.coupon",
        &format!("UPDATE market.coupon SET party_id = '{OTHER_PERSON}'"),
    );
    assert_eq!(
        prepare(&world, 2, "0a", &code).await,
        Err("WLT-2221".to_owned())
    );
    world.seed(
        "market.coupon",
        &format!("UPDATE market.coupon SET party_id = '{PERSON}'"),
    );
    for key in 3..7 {
        let done = prepare(&world, key, "0a", "wrong-code-1").await;
        assert_eq!(done, Err("WLT-2221".to_owned()));
    }
    // Five failures: the right code is refused too.
    assert_eq!(
        prepare(&world, 7, "0a", &code).await,
        Err("WLT-2222".to_owned())
    );
}

// Verifies: MKT-092, MKT-093. The sheet shows amount, discount and total; only the total can
// be submitted, the last use goes to one payment, and a failed one frees it.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "tasks of their own run at one moment"
)]
async fn a_use_is_reserved_at_submission_and_confirmed_or_freed_by_the_known_end() {
    let world = World::new().await;
    world.payments("open");
    world.coupon_offer("0c", "save-fifty", 50, "partner", 1);
    let sheet = prepare(&world, 1, "0a", "save-fifty").await.unwrap();
    assert_eq!(sheet["amount"]["minorUnits"], "500");
    assert_eq!(sheet["discount"]["minorUnits"], "50");
    assert_eq!(sheet["total"]["minorUnits"], "450");
    assert_eq!(sheet, prepare(&world, 1, "0a", "save-fifty").await.unwrap());
    prepare(&world, 2, "0b", "save-fifty").await.unwrap();
    assert_eq!(uses(&world), "0 0 1", "a sheet reserves nothing");
    assert!(
        submit(&world, "0a", 1, 500).await.is_err(),
        "not what was shown"
    );
    let (first, second) = (world.clone(), world.clone());
    let both = (
        tokio::spawn(async move { submit(&first, "0a", 1, 450).await }),
        tokio::spawn(async move { submit(&second, "0b", 2, 450).await }),
    );
    let done = [both.0.await.unwrap(), both.1.await.unwrap()];
    assert_eq!(done.iter().filter(|d| d.is_ok()).count(), 1, "{done:?}");
    assert_eq!(uses(&world), "0 50 0");
    let taken = if done[0].is_ok() { 1 } else { 2 };
    world.finished(movement(taken), false).await;
    world.finished(movement(taken), false).await;
    assert_eq!(uses(&world), "0 0 1");
    // The other one, which was refused, may now pass.
    let (end, n) = if taken == 1 { ("0b", 2) } else { ("0a", 1) };
    submit(&world, end, n, 450).await.unwrap();
    world.finished(movement(n), true).await;
    assert_eq!(uses(&world), "50 0 0");
}

// Verifies: MKT-090, MKT-093. A discount of the institution reaches the shop after the hold;
// a changed program cannot set a discount of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_discount_of_the_institution_is_owed_to_the_shop_after_the_hold() {
    let world = World::new().await;
    world.payments("open");
    world.coupon_offer("0c", "save-fifty", 50, "institution", 10);
    prepare(&world, 1, "0a", "save-fifty").await.unwrap();
    let request = id("req", "0a");
    let changes = [
        ("discount = 499", "no such discount"),
        (
            "discount = 0, coupon_hash = NULL, state = 'processing'",
            "what the customer sees",
        ),
    ];
    for (set, why) in changes {
        let statement = format!(
            "UPDATE market.payment_request SET {set}, movement_id = '{}' WHERE id = '{request}'",
            movement(7)
        );
        let said = world.as_module(&statement).unwrap_err();
        assert!(said.contains(why), "{said}");
    }
    submit(&world, "0a", 1, 450).await.unwrap();
    world.finished(movement(1), true).await;
    assert_eq!(uses(&world), "0 50 9");
    world.hold_passes();
    world.pays().await;
    let asked = world.others.said().rewards.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].kind, RewardKind::PromotionCredit);
    assert_eq!(asked[0].money, Some(xaf(50)));
    assert!(asked[0].shop.is_some());
    world.finished(asked[0].movement, true).await;
    assert_eq!(uses(&world), "50 0 9");
    // Money back is never more than the customer paid.
    let refunded = format!(
        "SELECT (market.reserve_refund('{request}', '{}', '{}', 'caller', \
         '00000000-0000-4000-8000-000000000001', 451, 'XAF')).outcome",
        id("ptn", "0a"),
        movement(8)
    );
    let said = world.as_module(&refunded).unwrap();
    assert!(said.contains("NOT_POSSIBLE"), "{said}");
}
