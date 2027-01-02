// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes, links and payments.

use kit_contract::{Body, Caller, Door as _};
use merchants::{CardNews, Charge, Moved, Stand};
use serde_json::{Value, json};

use crate::help::{STATIC, sale};
use crate::seed::{CASHIER, LINK, ME, MERCHANT, NUMBER, ONCE, SHOP, TILL, moment, movement};
use crate::stage::{money, receipt, stage};
use crate::world::World;

const TAKEN: &str = "WLT-2106";

async fn opened(words: &str) -> World {
    stage(words.to_owned()).await
}

// Verifies: MER-031 (P, E), MER-035 (P, I, F).
#[tokio::test(flavor = "multi_thread")]
async fn a_single_use_code_takes_one_payment_of_two_payers() {
    for (words, code, amount) in [("shop+once", ONCE, 1500), ("shop+link", LINK, 1000)] {
        let world = opened(words).await;
        let sale = sale(Some(code), amount, Stand::Asking);
        let (one, two) = tokio::join!(world.claims(1, &sale), world.claims(2, &sale));
        let refused: Vec<_> = [&one, &two]
            .into_iter()
            .filter_map(|d| d.as_ref().err())
            .collect();
        assert_eq!(refused, [TAKEN], "{code}");
        // The same payer asks again after a crash and still has the place.
        let number = if one.is_ok() { 1 } else { 2 };
        world.claims(number, &sale).await.unwrap();
        world
            .moves(
                number,
                crate::help::sale(Some(code), amount, Stand::Completed),
            )
            .await
            .unwrap();
        assert_eq!(world.claims(3, &sale).await, Err(TAKEN.to_owned()));
    }
}

// Verifies: MER-035 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_that_fails_gives_the_code_back() {
    let world = opened("shop+once").await;
    let ask = sale(Some(ONCE), 1500, Stand::Asking);
    world.claims(1, &ask).await.unwrap();
    world
        .moves(1, sale(Some(ONCE), 1500, Stand::NotPaid))
        .await
        .unwrap();
    world.claims(2, &ask).await.unwrap();
    // Late news of the first one change nothing.
    world
        .moves(1, sale(Some(ONCE), 1500, Stand::Running))
        .await
        .unwrap();
    assert_eq!(world.claims(3, &ask).await, Err(TAKEN.to_owned()));
}

// Verifies: MER-032 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_link_is_paid_as_often_as_it_says() {
    let world = opened("shop+links").await;
    let ask = sale(Some(LINK), 1000, Stand::Asking);
    let done = tokio::join!(
        world.claims(1, &ask),
        world.claims(2, &ask),
        world.claims(3, &ask),
        world.claims(4, &ask),
        world.claims(5, &ask),
        world.claims(6, &ask)
    );
    let all = [done.0, done.1, done.2, done.3, done.4, done.5];
    assert_eq!(all.iter().filter(|d| d.is_ok()).count(), 5, "{all:?}");
    for (number, claimed) in (1..).zip(&all) {
        if claimed.is_ok() {
            world
                .moves(number, sale(Some(LINK), 1000, Stand::Completed))
                .await
                .unwrap();
        }
    }
    let listed = world
        .does(ME, "ListLinks", 1, json!({"merchantId": MERCHANT}))
        .await
        .unwrap();
    assert_eq!(listed["links"][0]["paidTotal"], money(5000));
    assert_eq!(listed["links"][0]["state"], "MERCHANT_CODE_STATE_PAID");
}

// Verifies: MER-042 (P, F), MER-034 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_code_in_use_is_not_cancelled_and_its_end_stops_no_payment() {
    let world = opened("shop+once").await;
    world
        .claims(1, &sale(Some(ONCE), 1500, Stand::Asking))
        .await
        .unwrap();
    let cancel = json!({"merchantId": MERCHANT, "codeId": ONCE});
    assert_eq!(
        world.does(ME, "CancelLink", 1, cancel.clone()).await,
        Err(TAKEN.to_owned())
    );
    world.later(301);
    assert!(world.tends().await);
    world
        .moves(1, sale(Some(ONCE), 1500, Stand::Completed))
        .await
        .unwrap();
    assert_eq!(world.published("paymentReceived"), 1);
    // One that nobody uses ends and is then refused.
    let world = opened("shop+once").await;
    world.later(301);
    let ask = sale(Some(ONCE), 1500, Stand::Asking);
    assert_eq!(world.claims(1, &ask).await, Err(TAKEN.to_owned()));
    let world = opened("shop+once").await;
    world.does(ME, "CancelLink", 1, cancel).await.unwrap();
    assert_eq!(world.claims(1, &ask).await, Err(TAKEN.to_owned()));
}

// Verifies: MER-050 (I), MER-051 (F, E), MER-054 (P, I), MER-070 (I).
#[tokio::test(flavor = "multi_thread")]
async fn news_that_come_twice_or_late_count_once() {
    let world = opened("shop").await;
    let state = || {
        world
            .db
            .ask("SELECT string_agg(state, ',') FROM merchants.payment")
    };
    world
        .moves(1, sale(STATIC, 1000, Stand::Running))
        .await
        .unwrap();
    assert_eq!(
        (state().as_str(), world.published("paymentReceived")),
        ("not_yet_received", 0)
    );
    let done = sale(STATIC, 1000, Stand::Completed);
    let (one, two) = tokio::join!(world.moves(1, done.clone()), world.moves(1, done.clone()));
    one.unwrap();
    two.unwrap();
    for late in [Stand::Running, Stand::NotPaid, Stand::Completed] {
        world.moves(1, sale(STATIC, 1000, late)).await.unwrap();
    }
    assert_eq!(
        (state().as_str(), world.published("paymentReceived")),
        ("received", 1)
    );
    let ask = json!({"merchantId": MERCHANT, "group": "MERCHANT_REPORT_GROUP_DAY",
        "fromDate": "2026-12-01", "toDate": "2026-12-01"});
    let report = world.does(ME, "GetReport", 1, ask).await.unwrap();
    assert_eq!(report["total"]["net"], money(988));
    assert!(world.tends().await && world.tends().await);
    assert_eq!(world.asked("kind: \"paid\""), 1);
}

// Verifies: MER-051 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_movement_without_an_answer_shows_nothing_as_paid() {
    let world = opened("shop").await;
    world.outside.state().silent.insert("moved");
    let done = world.moves(1, sale(STATIC, 1000, Stand::Completed)).await;
    assert_eq!(done, Err("WLT-0010".to_owned()));
    assert_eq!(world.db.ask("SELECT count(*) FROM merchants.payment"), "0");
}

// Verifies: MER-041 (S, E), MER-044 (I), MER-034 (U).
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_code_takes_no_money() {
    let world = opened("shop").await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL});
    let new = world.does(ME, "ReplaceCode", 1, ask.clone()).await.unwrap();
    let old = sale(STATIC, 1000, Stand::Asking);
    assert_eq!(world.claims(1, &old).await, Err(TAKEN.to_owned()));
    let id = new["code"]["id"].as_str().unwrap();
    world
        .claims(2, &sale(Some(id), 1000, Stand::Asking))
        .await
        .unwrap();
    let mut poster = ask;
    poster["position"] = json!(0);
    let poster = world.does(ME, "GetPoster", 3, poster).await.unwrap();
    assert_eq!(poster["code"]["id"], id);
    // Money that came all the same is shown and reported.
    world
        .moves(3, sale(STATIC, 1000, Stand::Completed))
        .await
        .unwrap();
    assert!(world.tends().await);
    assert_eq!(world.asked("paid_after_end"), 1);
}

// Verifies: MER-041 (S), MER-050 (S), MER-070 (S).
#[tokio::test(flavor = "multi_thread")]
async fn whoever_pays_another_amount_or_names_another_place_pays_no_code() {
    let world = opened("shop+link").await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(1000)});
    let code = world.does(ME, "CreateDynamicCode", 1, ask).await.unwrap();
    let code = code["code"]["id"].as_str().unwrap().to_owned();
    let states = || {
        world
            .db
            .ask("SELECT state FROM merchants.code WHERE kind = 'dynamic'")
    };
    // Before the money is taken it is refused.
    for amount in [1, 999, 1001] {
        let asked = sale(Some(&code), amount, Stand::Asking);
        assert_eq!(world.claims(1, &asked).await, Err(TAKEN.to_owned()));
    }
    // What has come all the same is money for the shop, and the code still waits.
    let less = sale(Some(&code), 1, Stand::Completed);
    world.moves(2, less).await.unwrap();
    let foreign = sale(Some("qrc_01jv000000e0080000000000zz"), 5, Stand::Completed);
    world.moves(3, foreign).await.unwrap();
    let mut none = sale(None, 7, Stand::Completed);
    none.place = None;
    world.moves(4, none).await.unwrap();
    let kept = "SELECT string_agg(amount || ' ' || state || ' ' || (code_row IS NULL), ','
        ORDER BY amount) FROM merchants.payment";
    assert_eq!(
        (states().as_str(), world.db.ask(kept).as_str()),
        ("open", "1 received true,5 received true,7 received true")
    );
    while world.asked("paid_otherwise") < 3 {
        assert!(world.tends().await);
    }
    let whole = sale(Some(&code), 1000, Stand::Completed);
    world.moves(5, whole).await.unwrap();
    assert_eq!(states(), "paid");
}

fn scan(amount: i64) -> Value {
    json!({"merchantId": MERCHANT, "tillId": TILL, "payerCode": "482913", "amount": money(amount)})
}

// Verifies: MER-036 (E, S).
#[tokio::test(flavor = "multi_thread")]
async fn above_the_limit_the_customer_approves_too() {
    let world = opened("shop").await;
    let seen = |part: &str| world.asked(part);
    world
        .does(ME, "RequestByCustomerCode", 1, scan(50_000))
        .await
        .unwrap();
    world
        .does(ME, "RequestByCustomerCode", 2, scan(50_001))
        .await
        .unwrap();
    assert_eq!((seen(" 50000 false"), seen(" 50001 true")), (1, 1));
    // The same key charges once, and without an answer the payment stays open.
    world
        .does(ME, "RequestByCustomerCode", 1, scan(50_000))
        .await
        .unwrap();
    assert_eq!(seen(" 50000 "), 1);
    world.outside.state().silent.insert("charge_customer");
    let _lost = world.does(ME, "RequestByCustomerCode", 3, scan(700)).await;
    let open =
        "SELECT count(*) FROM merchants.payment WHERE amount = 700 AND state = 'not_yet_received'";
    assert_eq!(world.db.ask(open), "1");
    world.outside.state().silent.clear();
    // Later it is asked what became of it; it is never charged a second time.
    world.outside.state().charge = Charge::Moved(movement(7));
    world.outside.state().moved.insert(
        movement(7).to_string(),
        Moved::Sale(Box::new(sale(None, 700, Stand::Completed))),
    );
    world.later(120);
    let _worked = world.tends().await;
    assert_eq!(seen("charge_customer"), 2);
}

// Verifies: MER-037 (S, F), MER-043 (F), MER-040 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_card_is_charged_once_and_booked_once() {
    let world = opened("shop").await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(1000),
        "tip": money(100)});
    world.outside.state().silent.insert("start_card");
    let _lost = world.does(ME, "StartCardPayment", 1, ask.clone()).await;
    world.outside.state().silent.clear();
    let state = || world.db.ask("SELECT state FROM merchants.payment");
    assert_eq!(state(), "not_yet_received");
    let _again = world.does(ME, "StartCardPayment", 1, ask).await;
    world.later(120);
    assert!(world.tends().await);
    assert_eq!(
        (state().as_str(), world.asked("book_card")),
        ("not_yet_received", 0)
    );
    world.outside.state().card = CardNews::Paid {
        card_ref: "card-1".to_owned(),
        amount: 1100,
    };
    let mut booked = sale(None, 1000, Stand::Completed);
    booked.tip = 100;
    booked.method = Some("card");
    let key = world.db.ask("SELECT card_key FROM merchants.payment");
    booked.key = Some(key);
    world
        .outside
        .state()
        .moved
        .insert(movement(55).to_string(), Moved::Sale(Box::new(booked)));
    for step in 2..5 {
        world.later(step * 120);
        world.tends().await;
    }
    assert_eq!(state(), "received");
    assert_eq!(
        (world.asked("start_card") <= 1, world.asked("book_card")),
        (true, 1)
    );
    assert_eq!(world.published("paymentReceived"), 1);
}

// Verifies: MER-037 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_card_charged_with_another_amount_is_not_booked() {
    let world = opened("shop").await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(1000)});
    world.does(ME, "StartCardPayment", 1, ask).await.unwrap();
    world.outside.state().card = CardNews::Paid {
        card_ref: "card-1".to_owned(),
        amount: 1,
    };
    world.later(120);
    world.tends().await;
    assert_eq!(world.asked("alert"), 1, "{:?}", world.outside.state().calls);
    assert_eq!(
        world.db.ask("SELECT state FROM merchants.payment"),
        "not_yet_received"
    );
}

// Verifies: MER-014 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_till_with_cashiers_sells_only_in_a_shift() {
    let world = opened("shop+cashier").await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(700)});
    assert_eq!(
        world
            .does(CASHIER, "CreateDynamicCode", 1, ask.clone())
            .await,
        Err("WLT-2103".to_owned())
    );
    let shift = json!({"merchantId": MERCHANT, "tillId": TILL});
    world.does(CASHIER, "OpenShift", 2, shift).await.unwrap();
    world
        .does(CASHIER, "CreateDynamicCode", 3, ask)
        .await
        .unwrap();
}

// Verifies: MER-053 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_and_a_wrong_receipt_code_are_the_same() {
    let world = opened("shop+paid+rival").await;
    let ask = |merchant: &str, code: &str| json!({"merchantId": merchant, "receiptCode": code});
    let rival = MERCHANT.replace("0800000000000", "0900000000000");
    let own = receipt(1);
    let good = world
        .does(ME, "CheckReceipt", 1, ask(MERCHANT, &own))
        .await
        .unwrap();
    assert_eq!(good["amount"], money(1000));
    let foreign = world
        .does(crate::seed::RIVAL, "CheckReceipt", 1, ask(&rival, &own))
        .await;
    let wrong = world
        .does(ME, "CheckReceipt", 1, ask(MERCHANT, &receipt(2)))
        .await;
    assert_eq!(
        (foreign.clone(), wrong),
        (Err("WLT-0004".to_owned()), foreign)
    );
}

// Verifies: MER-033 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_code_says_nothing_about_a_person() {
    let world = opened("shop+links+paid").await;
    for code in [NUMBER, LINK, crate::seed::CODE] {
        let target = world
            .first("ResolveCode", 1, json!({"code": code}))
            .await
            .unwrap();
        assert!(!target.to_string().contains("pty_"), "{target}");
    }
}

// Verifies: MER-085 (F, E), MER-086 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_merchant_takes_no_new_payment_and_ends_the_old_one() {
    let world = opened("shop+links").await;
    let ask = sale(Some(LINK), 1000, Stand::Asking);
    world.claims(1, &ask).await.unwrap();
    let status = |state: &str| {
        json!({"merchantId": MERCHANT, "etag": world.etag(),
        "reasonCode": "checked", "status": format!("MERCHANT_STATE_{state}")})
    };
    world
        .staff("SetStatus", 1, status("RESTRICTED"))
        .await
        .unwrap();
    world.claims(2, &ask).await.unwrap();
    for (name, ask) in [
        (
            "CreateLink",
            json!({"kind": "MERCHANT_LINK_KIND_MANUAL", "uses": 1,
            "expiresAt": moment(600), "amount": money(100)}),
        ),
        ("AddTill", json!({})),
    ] {
        let mut ask = ask;
        ask["merchantId"] = json!(MERCHANT);
        ask["shopId"] = json!(SHOP);
        assert_eq!(
            world.does(ME, name, 9, ask).await,
            Err("WLT-2111".to_owned()),
            "{name}"
        );
    }
    world
        .staff("SetStatus", 2, status("SUSPENDED"))
        .await
        .unwrap();
    assert_eq!(world.claims(3, &ask).await, Err("WLT-2105".to_owned()));
    world
        .moves(1, sale(Some(LINK), 1000, Stand::Completed))
        .await
        .unwrap();
    assert_eq!(world.published("paymentReceived"), 1);
    assert_eq!(world.published("statusChanged"), 2);
}

// Verifies: MER-055 (S), MER-072 (P, I).
#[tokio::test(flavor = "multi_thread")]
async fn totals_are_the_sum_of_the_payments() {
    let world = opened("shop+till2").await;
    let mut wanted = 0;
    for (number, amount) in (1..).zip([1000, 1, 999, 123_456, 77]) {
        let mut one = sale(None, amount, Stand::Completed);
        one.reference = Some(crate::seed::reference(number));
        world.moves(number, one).await.unwrap();
        wanted += amount;
    }
    for group in ["TILL", "SHOP", "DAY", "MONTH", "SHIFT", "HOUR"] {
        let ask = json!({"merchantId": MERCHANT, "group": format!("MERCHANT_REPORT_GROUP_{group}"),
            "fromDate": "2026-12-01", "toDate": "2026-12-01"});
        let Ok(report) = world.does(ME, "GetReport", 1, ask).await else {
            assert_eq!(group, "HOUR");
            continue;
        };
        let sum: i64 = report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                row["gross"]["minorUnits"]
                    .as_str()
                    .unwrap()
                    .parse::<i64>()
                    .unwrap()
            })
            .sum();
        assert_eq!(
            (sum, &report["total"]["gross"]),
            (wanted, &money(wanted)),
            "{group}"
        );
    }
}

// Verifies: ARC-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_and_an_unknown_identifier_are_refused_alike() {
    let world = opened("shop+paid+rival").await;
    let none = MERCHANT.replace("0800000000000", "0a00000000000");
    let stranger = crate::seed::RIVAL;
    let before = world.effects();
    let cases = [
        (
            "GetMerchant",
            json!({"merchantId": MERCHANT, "withOpenItems": true}),
            json!({"merchantId": none, "withOpenItems": true}),
        ),
        (
            "GetPaper",
            json!({"movementId": crate::seed::movement(1).to_string()}),
            json!({"movementId": crate::seed::movement(99).to_string()}),
        ),
        (
            "Upgrade",
            json!({"merchantId": MERCHANT, "etag": 1, "kind": "MERCHANT_KIND_REGISTERED",
                "applicationId": "app_01jv000000e00800000000000a"}),
            json!({"merchantId": none, "etag": 1, "kind": "MERCHANT_KIND_REGISTERED",
                "applicationId": "app_01jv000000e00800000000000a"}),
        ),
    ];
    for (name, foreign, unknown) in cases {
        let mut told = Vec::new();
        for request in [foreign, unknown] {
            let call = World::ask(name, Caller::Customer).call().unwrap();
            let call = crate::world::signed_in(&call, stranger);
            let call = call.with_key(World::key(7));
            let done = world.call(&call, name, Body::new(request)).await;
            assert!(done.is_err(), "{name}: an answer");
            told.push(done.map_err(|refused| format!("{refused:?}")).err());
        }
        assert_eq!(told.first(), told.last(), "{name}");
    }
    assert_eq!(world.effects(), before);
}
