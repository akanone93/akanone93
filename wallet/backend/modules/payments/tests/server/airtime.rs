// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Airtime and data: a wrong number or operator, another's number without confirmation, a
//! changed bundle, the same top-up twice and an unknown outcome.

use kit_contract::{Caller, Wire};
use kit_ids::MovementId;
use payments::{
    ImportedProduct, MovementNews, MovementSeen, Operator, PaymentApi, PaymentBiller, PaymentError,
    PrepareAirtimeRequest, PrepareAirtimeResponse, op,
};
use serde_json::{Value, json};

use crate::bills::refused;
use crate::stubs::{biller, money};
use crate::world::World;

pub(crate) const OWN: &str = "+251911000001";
const THEIRS: &str = "+251911000002";

fn operator_biller(kind: &str, code: &str) -> payments::ImportedBiller {
    let mut imported = biller(code, "Telecom");
    let mut shown = imported.shown.write();
    shown["kind"] = json!(kind);
    shown["readsBill"] = json!(false);
    imported.shown = PaymentBiller::accept(shown).unwrap();
    imported
}

pub(crate) async fn world() -> World {
    let world = World::new().await;
    world.stub.set(|s| {
        s.billers = vec![
            operator_biller("PAYMENT_KIND_AIRTIME", "tele"),
            operator_biller("PAYMENT_KIND_DATA", "data"),
        ];
        s.products = vec![ImportedProduct {
            biller_code: "data".to_owned(),
            product_id: "gb1".to_owned(),
            names: vec![("en".to_owned(), "One gigabyte".to_owned())],
            price: money(2_000),
            validity: None,
        }];
        for (number, code) in [(OWN, "tele"), (THEIRS, "tele"), ("+251911000003", "data")] {
            let operator = Operator {
                number: number.to_owned(),
                code: code.to_owned(),
            };
            s.operators.insert(number.to_owned(), operator);
        }
    });
    let mut ctx = world.context();
    let done = world.module.refresh_catalogue(&mut ctx).await.unwrap();
    assert!(done, "{:?}", world.stub.set(|s| s.alerts.clone()));
    world
}

async fn send(
    world: &World,
    admitted: &kit_contract::Admitted<op::PrepareAirtime>,
    mut value: Value,
) -> Result<PrepareAirtimeResponse, String> {
    value["source"] = json!({"walletId": "wal_01m8qedc00e008000000000001"});
    let request = PrepareAirtimeRequest::accept(value).unwrap();
    let mut ctx = world.context();
    let answer = world
        .module
        .prepare_airtime(&mut ctx, admitted, request)
        .await;
    answer.map_err(|e| format!("{e:?}"))
}

pub(crate) async fn top_up(world: &World, value: Value) -> Result<PrepareAirtimeResponse, String> {
    let admitted = world.call::<op::PrepareAirtime>(Caller::Customer);
    send(world, &admitted, value).await
}

pub(crate) fn amount(number: &str, minor_units: i64) -> Value {
    json!({"number": number, "amount": money(minor_units).write()})
}

pub(crate) async fn told(world: &World, prepared: &PrepareAirtimeResponse, news: MovementNews) {
    let seen = MovementSeen {
        quote_id: prepared.quote.quote_id,
        movement_id: MovementId::parse("mov_01m8qedc00e008000000000001").unwrap(),
        movement_type: "airtime_purchase".to_owned(),
        amount: prepared.quote.amount,
        source_party: None,
        news,
    };
    let mut ctx = world.context();
    world.module.movement_event(&mut ctx, seen).await.unwrap();
}

// Verifies: PMT-050, PMT-052.
// Example: PMT-052/a (S).
#[tokio::test]
async fn another_number_needs_the_confirmation_and_a_known_operator() {
    let world = world().await;
    let refusal = top_up(&world, amount(THEIRS, 5_000)).await.unwrap_err();
    assert_eq!(refusal, refused(PaymentError::IrreversibleConfirmation));
    assert!(top_up(&world, amount("0911000001", 5_000)).await.is_err());
    let mine = top_up(&world, amount(OWN, 5_000)).await;
    assert!(mine.is_ok_and(|a| a.own_number && a.operator_code.as_str() == "tele"));
    let mut confirmed = amount(THEIRS, 5_000);
    confirmed["irreversibleConfirmed"] = json!(true);
    assert!(!top_up(&world, confirmed).await.unwrap().own_number);
    let mut nobody = amount("+251900000000", 5_000);
    nobody["irreversibleConfirmed"] = json!(true);
    let nobody = top_up(&world, nobody).await.unwrap_err();
    assert_eq!(nobody, refused(PaymentError::OperatorNotFound));
    // An answer about another number is no answer.
    world.stub.set(|s| {
        let wrong = Operator {
            number: THEIRS.to_owned(),
            code: "tele".to_owned(),
        };
        s.operators.insert(OWN.to_owned(), wrong);
    });
    let wrong = top_up(&world, amount(OWN, 700)).await.unwrap_err();
    assert_eq!(wrong, refused(PaymentError::BillerNoAnswer));
    let stored = "SELECT string_agg(purchase::text, '') FROM payment.purchase";
    assert!(!world.db.ask(stored).contains("911000002"));
}

// Verifies: PMT-051 (C).
#[tokio::test]
async fn a_bundle_is_sold_only_at_the_price_of_the_catalogue() {
    let world = world().await;
    let number = "+251911000003";
    let bundle = |product: &str, price: i64| {
        json!({"number": number, "productId": product, "price": money(price).write(),
            "irreversibleConfirmed": true})
    };
    let changed = |price| refused(PaymentError::ProductChanged { price });
    let old = top_up(&world, bundle("gb1", 1_000)).await.unwrap_err();
    assert_eq!(old, changed(Some(money(2_000))));
    let gone = top_up(&world, bundle("gb9", 2_000)).await.unwrap_err();
    assert_eq!(gone, changed(None));
    // A bundle of another operator.
    let mut foreign = bundle("gb1", 2_000);
    foreign["number"] = json!(OWN);
    let foreign = top_up(&world, foreign).await.unwrap_err();
    assert_eq!(foreign, refused(PaymentError::OperatorNotFound));
    let sold = top_up(&world, bundle("gb1", 2_000)).await.unwrap();
    assert_eq!(sold.quote.amount, money(2_000));
}

// Verifies: PMT-015, PMT-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_same_top_up_is_open_only_once() {
    let world = world().await;
    let one = world.call::<op::PrepareAirtime>(Caller::Customer);
    let two = world.call::<op::PrepareAirtime>(Caller::Customer);
    let (one, two) = tokio::join!(
        send(&world, &one, amount(OWN, 5_000)),
        send(&world, &two, amount(OWN, 5_000))
    );
    assert_eq!(one.is_ok(), two.is_err(), "one of two");
    let lost = one.as_ref().err().or(two.as_ref().err()).unwrap();
    assert_eq!(*lost, refused(PaymentError::AlreadyBeingPaid));
    let first = one.or(two).unwrap();
    // While the outcome is not known, no second top-up.
    told(&world, &first, MovementNews::Started).await;
    let pending = top_up(&world, amount(OWN, 5_000)).await.unwrap_err();
    assert_eq!(pending, refused(PaymentError::AlreadyBeingPaid));
    told(&world, &first, MovementNews::Refused).await;
    let repeated = top_up(&world, amount(OWN, 5_000)).await.unwrap();
    assert_ne!(repeated.purchase_id, first.purchase_id);
    world.stub.rules.lock().unwrap().lookups_per_hour = 5;
    let mut answered = String::new();
    for n in 0..6 {
        answered = top_up(&world, amount(OWN, 100 + n))
            .await
            .err()
            .unwrap_or_default();
    }
    assert_eq!(answered, refused(PaymentError::TooManyChecks));
}
