// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paying in a shop: false, used and changed codes, tips, names that deceive, and a
//! single-use code of two customers.

use kit_contract::Caller;
use std::sync::atomic::Ordering;

use kit_contract::{Admitted, Channel, Wire};
use kit_ids::MovementId;
use payments::{
    ListPurchasesRequest, MovementNews, MovementSeen, PaymentApi, PrepareMerchantRequest,
    PrepareMerchantResponse, Resolved, Shop, ShopRef, op,
};
use serde_json::{Value, json};

use crate::stubs::money;
use crate::world::World;

const WALLET: &str = "wal_01m8qedc00e008000000000001";

pub(crate) fn shop(single_use: bool, fixed: Option<i64>) -> Shop {
    Shop {
        merchant_id: "mer_01m8qedc00e008000000000001".to_owned(),
        place: ShopRef {
            shop_id: "sto_01m8qedc00e008000000000001".to_owned(),
            till_id: None,
            code_id: "qrc_01m8qedc00e008000000000001".to_owned(),
        },
        name: "Blue Door Bakery".to_owned(),
        name_in_code: None,
        category: "food".to_owned(),
        shop_name: None,
        verified: true,
        age_days: 400,
        currency: kit_money::Currency::parse("ETB").unwrap(),
        fixed: fixed.map(money),
        single_use,
        tips: true,
    }
}

pub(crate) fn leads(world: &World, code: &str, to: Shop) {
    let found = Resolved::Shop(Box::new(to));
    world.stub.set(|s| s.codes.insert(code.to_owned(), found));
}

pub(crate) fn asked(code: &str, more: &Value) -> PrepareMerchantRequest {
    let mut value = json!({"code": code, "source": {"walletId": WALLET}, "nameConfirmed": true});
    for (key, part) in more.as_object().into_iter().flatten() {
        value[key.as_str()] = part.clone();
    }
    PrepareMerchantRequest::accept(value).unwrap()
}

pub(crate) async fn send(
    world: &World,
    admitted: &Admitted<op::PrepareMerchant>,
    request: PrepareMerchantRequest,
) -> Result<PrepareMerchantResponse, String> {
    let mut ctx = world.context();
    let answer = world
        .module
        .prepare_merchant(&mut ctx, admitted, request)
        .await;
    answer.map_err(|e| format!("{e:?}"))
}

/// The refusal of this request, or `prepared`.
pub(crate) async fn outcome(world: &World, code: &str, more: Value) -> String {
    let admitted = world.call::<op::PrepareMerchant>(Caller::Customer);
    let answer = send(world, &admitted, asked(code, &more)).await;
    answer.map_or_else(|e| e, |_| "prepared".to_owned())
}

pub(crate) fn purchases(world: &World) -> String {
    world.db.ask("SELECT count(*) FROM payment.purchase")
}

// Verifies: PMT-060, PMT-061, PMT-063, PMT-064, PMT-065.
// Example: PMT-063/a.
// Example: PMT-064/a (S).
#[tokio::test]
async fn only_what_merchants_answers_is_paid() {
    let world = World::new().await;
    leads(&world, "000201shop", shop(false, Some(7_500)));
    world.stub.set(|s| {
        s.codes.insert("person".to_owned(), Resolved::Person);
        s.codes.insert("foreign".to_owned(), Resolved::NotSupported);
    });
    for address in [
        "https://pay.example/1",
        "000201www.pay.example",
        "other:123",
        "intent://x",
    ] {
        let found = outcome(&world, address, json!({})).await;
        assert!(found.contains("CODE_NOT_SUPPORTED"), "{address}: {found}");
    }
    for (code, expected) in [
        ("person", "PERSONAL_CODE"),
        ("foreign", "CODE_NOT_SUPPORTED"),
        ("unknown", "CODE_NOT_PAYABLE"),
    ] {
        let found = outcome(&world, code, json!({})).await;
        assert!(found.contains(expected), "{code}: {found}");
    }
    let unseen = outcome(&world, "000201shop", json!({"nameConfirmed": false})).await;
    assert!(unseen.contains("CONFIRMATION_NEEDED"), "{unseen}");
    let changed = json!({"amount": money(7_501).write()});
    let found = outcome(&world, "000201shop", changed).await;
    assert!(found.contains("AMOUNT_NOT_ALLOWED"), "{found}");
    let dollars = kit_money::Money::new(kit_money::Currency::parse("USD").unwrap(), 7_500);
    let other = json!({"amount": dollars.write()});
    let found = outcome(&world, "000201shop", other).await;
    assert!(found.contains("AMOUNT_NOT_ALLOWED"), "{found}");
    assert_eq!(purchases(&world), "0");
    let admitted = world.call::<op::PrepareMerchant>(Caller::Customer);
    let request = asked("000201shop", &json!({}));
    let first = send(&world, &admitted, request.clone()).await.unwrap();
    let again = send(&world, &admitted, request).await.unwrap();
    assert_eq!(first.purchase_id, again.purchase_id);
    assert_eq!(first.quote.quote_id, again.quote.quote_id);
    assert_eq!(first.quote.amount, money(7_500));
    assert_eq!(purchases(&world), "1");
    // The purchase follows its movement, is listed, and no biller is asked about it.
    let mut ctx = world.context();
    let seen = MovementSeen {
        quote_id: first.quote.quote_id,
        movement_id: MovementId::parse("mov_01m8qedc00e008000000000001").unwrap(),
        movement_type: "merchant_payment".to_owned(),
        amount: money(7_500),
        source_party: None,
        news: MovementNews::Completed,
    };
    world.module.movement_event(&mut ctx, seen).await.unwrap();
    assert_eq!(
        world.module.collect_payments(&mut ctx, 10).await.unwrap(),
        0
    );
    let admitted = world.call::<op::ListPurchases>(Caller::Customer);
    let request = ListPurchasesRequest::accept(json!({})).unwrap();
    let listed = world
        .module
        .list_purchases(&mut ctx, &admitted, request)
        .await;
    assert_eq!(listed.unwrap().purchases.len(), 1);
    let paid = outcome(&world, "000201shop", json!({})).await;
    assert_eq!(paid, "prepared", "a code for many uses is paid again");
}

// Verifies: PMT-060, PMT-062, PMT-066 (C).
#[tokio::test]
async fn names_that_deceive_are_refused_and_doubts_are_told() {
    let world = World::new().await;
    for (n, name) in [
        "Blue\u{202e}Door",
        "Blue\u{200b}Door",
        "\u{412}lue Door",
        "Blue\nDoor",
    ]
    .into_iter()
    .enumerate()
    {
        let mut false_name = shop(false, Some(100));
        false_name.name = name.to_owned();
        leads(&world, &format!("bad{n}"), false_name);
        let found = outcome(&world, &format!("bad{n}"), json!({})).await;
        assert!(found.contains("CODE_NOT_PAYABLE"), "{n}: {found}");
    }
    assert_eq!(purchases(&world), "0");
    let mut young = shop(false, None);
    young.age_days = 29;
    young.verified = false;
    young.name_in_code = Some("Central Bank".to_owned());
    leads(&world, "young", young);
    let admitted = world.call::<op::PrepareMerchant>(Caller::Customer);
    let more = json!({"amount": money(1_000).write(), "tip": money(300).write(),
        "enteredName": "Green Door", "note": "bread"});
    let answer = send(&world, &admitted, asked("young", &more))
        .await
        .unwrap();
    assert_eq!(answer.warnings.len(), 4);
    assert_eq!(answer.tip, Some(money(300)));
    assert_eq!(answer.quote.amount, money(1_300));
    let too_much = json!({"amount": money(1_000).write(), "tip": money(301).write()});
    let found = outcome(&world, "young", too_much).await;
    assert!(found.contains("TIP_NOT_ALLOWED"), "{found}");
    let mut plain = shop(false, None);
    plain.tips = false;
    leads(&world, "plain", plain);
    let tipped = json!({"amount": money(1_000).write(), "tip": money(1).write()});
    let found = outcome(&world, "plain", tipped).await;
    assert!(found.contains("TIP_NOT_ALLOWED"), "{found}");
    let stored = "SELECT concat_ws(' ', amount, tip) FROM payment.purchase";
    assert_eq!(world.db.ask(stored), "1300 300");
    let raised = "UPDATE payment.purchase SET tip = 0";
    assert!(world.by_hand(raised).is_err());
}

// Verifies: PMT-065.
// Example: PMT-065/a (F).
#[tokio::test]
async fn a_single_use_code_is_held_by_one_customer() {
    let world = World::new().await;
    leads(&world, "once", shop(true, Some(7_500)));
    let one = world.call::<op::PrepareMerchant>(Caller::Customer);
    let two = world.other::<op::PrepareMerchant>();
    let request = asked("once", &json!({}));
    let (first, second) = tokio::join!(
        send(&world, &one, request.clone()),
        send(&world, &two, request.clone())
    );
    let refused = match (first, second) {
        (Ok(_), Err(refused)) | (Err(refused), Ok(_)) => refused,
        (first, second) => panic!("{} {}", first.is_ok(), second.is_ok()),
    };
    assert!(refused.contains("CODE_NOT_PAYABLE"), "{refused}");
    assert_eq!(purchases(&world), "1");
    // A second row for the code is refused by the database itself.
    let copy = "INSERT INTO payment.purchase (id, party_id, kind, merchant_id, shop_id, code_id, \
        single_use, bill_key, numbered, partial, amount, currency, quote_id, quote_expires_at, \
        returns_token, returns_receipt) SELECT gen_random_uuid(), party_id, kind, merchant_id, \
        shop_id, code_id, single_use, sha256('x'), numbered, partial, amount, currency, \
        'qte_01m8qedc00e008000000009999', quote_expires_at, false, false FROM payment.purchase";
    assert!(world.by_hand(copy).is_err());
}

// Verifies: PMT-071.
// Example: PMT-071/a (F).
#[tokio::test]
async fn a_payment_over_ussd_is_told_by_message_once_it_ended() {
    let world = World::new().await;
    leads(&world, "12345", shop(false, Some(500)));
    let admitted = world.person::<op::PrepareMerchant>(Channel::Ussd, None);
    let request = asked("12345", &json!({}));
    let prepared = send(&world, &admitted, request).await.unwrap();
    let mut ctx = world.context();
    let results = |world: &World| world.stub.set(|s| s.results.clone());
    // The session ends before approval: nothing was paid and nothing is told.
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
    assert_eq!(results(&world), []);
    let seen = MovementSeen {
        quote_id: prepared.quote.quote_id,
        movement_id: MovementId::parse("mov_01m8qedc00e008000000000001").unwrap(),
        movement_type: "merchant_payment".to_owned(),
        amount: money(500),
        source_party: None,
        news: MovementNews::Completed,
    };
    world.module.movement_event(&mut ctx, seen).await.unwrap();
    world.stub.mute.store(true, Ordering::Relaxed);
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
    world.stub.mute.store(false, Ordering::Relaxed);
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
    let told = results(&world);
    assert_eq!(told, [(prepared.purchase_id.as_str().to_owned(), true)]);
}
