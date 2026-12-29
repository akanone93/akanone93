// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Shops on the web: their keys, payments and notices.

use kit_contract::Hash;
use kit_ids::Instant;
use merchants::{Sale, ShopCall, Stand};
use serde_json::{Value, json};

use crate::help::{sale, told};
use crate::seed::{KEY, ME, MERCHANT, ORDER, SHOP, WEBHOOK, moment};
use crate::stage::{money, stage};
use crate::world::World;

async fn opened(words: &str) -> World {
    stage(words.to_owned()).await
}

fn call(world: &World, nonce: &str) -> ShopCall {
    let print = world
        .db
        .ask("SELECT fingerprint FROM merchants.api_key ORDER BY row_id LIMIT 1");
    ShopCall {
        fingerprint: Hash::parse(&print).unwrap(),
        signed_at: Instant::parse(&moment(0)).unwrap(),
        nonce: format!("nonce-0000-0000-{nonce}"),
        target: "POST /v1/payments".to_owned(),
        address: "192.0.2.7".to_owned(),
        body: Hash::parse(&"0".repeat(64)).unwrap(),
        signature: b"good".to_vec(),
    }
}

const REFUSED: &str = "WLT-2114";

/// Changes one thing about a call.
type Spoil = fn(&mut ShopCall);

// Verifies: MER-090 (S), MER-091 (S), MER-092 (S), MER-098 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_taken_once_with_its_own_key_time_and_place() {
    let world = opened("shop+key").await;
    let takes =
        async |call: &ShopCall| told(world.module.shop_call(&mut world.context(), call).await);
    let good = call(&world, "1");
    let (one, two) = tokio::join!(takes(&good), takes(&good));
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let caller = one.or(two).unwrap();
    assert_eq!(
        (caller.shop.as_str(), caller.key.as_str(), caller.test),
        (SHOP, KEY, false)
    );
    let wrong: [(&str, Spoil); 7] = [
        ("signature", |c| c.signature = b"bad".to_vec()),
        ("address", |c| "192.0.3.7".clone_into(&mut c.address)),
        ("no address", |c| "x".clone_into(&mut c.address)),
        ("old", |c| {
            c.signed_at = Instant::parse(&moment(-301)).unwrap();
        }),
        ("early", |c| {
            c.signed_at = Instant::parse(&moment(301)).unwrap();
        }),
        ("nonce", |c| "short".clone_into(&mut c.nonce)),
        ("key", |c| {
            c.fingerprint = Hash::parse(&"1".repeat(64)).unwrap();
        }),
    ];
    for (what, change) in wrong {
        let mut bad = call(&world, "2");
        change(&mut bad);
        assert_eq!(
            takes(&bad).await.map(|c| c.key),
            Err(REFUSED.to_owned()),
            "{what}"
        );
    }
    // Three a minute.
    takes(&call(&world, "3")).await.unwrap();
    takes(&call(&world, "4")).await.unwrap();
    assert_eq!(
        takes(&call(&world, "5")).await.map(|c| c.key),
        Err("WLT-0009".to_owned())
    );
    world.outside.state().silent.insert("verifies");
    assert_eq!(
        takes(&call(&world, "6")).await.map(|c| c.key),
        Err("WLT-0010".to_owned())
    );
}

// Verifies: MER-092 (E, S).
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_key_opens_nothing_and_an_old_one_ends_after_the_overlap() {
    let world = opened("shop+key").await;
    let good = call(&world, "1");
    let ask = json!({"merchantId": MERCHANT, "keyId": KEY});
    world.does(ME, "RevokeKey", 1, ask).await.unwrap();
    let taken = told(world.module.shop_call(&mut world.context(), &good).await);
    assert_eq!(taken.map(|c| c.key), Err(REFUSED.to_owned()));
    // The edge may have built the caller before.
    assert_eq!(
        world
            .server("CreateOnlinePayment", 2, order("A-1", 100))
            .await,
        Err(REFUSED.to_owned())
    );
    let world = opened("shop+key").await;
    let second = json!({"merchantId": MERCHANT, "shopId": SHOP, "name": "next",
        "environment": "MERCHANT_ENVIRONMENT_LIVE", "publicKey": "B".repeat(60),
        "scopes": ["MERCHANT_SCOPE_CREATE"], "addresses": [], "requestsPerMinute": 9,
        "returnAddresses": ["https://shop.example.test/back"], "paymentLimit": money(1),
        "dayLimit": money(1), "validTo": moment(86_400 * 60)});
    world.does(ME, "CreateKey", 1, second).await.unwrap();
    let old = |nonce: &str, at: i64| {
        let mut call = call(&world, nonce);
        call.signed_at = Instant::parse(&moment(at)).unwrap();
        call
    };
    told(
        world
            .module
            .shop_call(&mut world.context(), &old("1", 0))
            .await,
    )
    .unwrap();
    world.later(604_801);
    let late = told(
        world
            .module
            .shop_call(&mut world.context(), &old("2", 604_801))
            .await,
    );
    assert_eq!(late.map(|c| c.key), Err(REFUSED.to_owned()));
}

fn order(reference: &str, amount: i64) -> Value {
    json!({"orderReference": reference, "amount": money(amount), "expiresIn": 900,
        "returnAddress": "https://shop.example.test/back?order=1", "language": "en"})
}

// Verifies: MER-093 (P, I), MER-094 (S), MER-098 (S).
#[tokio::test(flavor = "multi_thread")]
async fn an_order_is_one_payment_within_the_limits_of_the_key() {
    let world = opened("shop+key").await;
    let asks = |key, reference: &str, amount| {
        let ask = order(reference, amount);
        let world = &world;
        async move { world.server("CreateOnlinePayment", key, ask).await }
    };
    let (one, two) = tokio::join!(asks(1, "A-1", 100_000), asks(2, "A-1", 100_000));
    assert_eq!(one.unwrap()["paymentId"], two.unwrap()["paymentId"]);
    assert_eq!(asks(3, "A-1", 99_999).await, Err("WLT-2113".to_owned()));
    assert_eq!(asks(4, "A-2", 50_001).await, Err("WLT-2115".to_owned()));
    asks(5, "A-3", 50_000).await.unwrap();
    assert_eq!(asks(6, "A-4", 1).await, Err("WLT-2115".to_owned()));
    let mut away = order("A-5", 1);
    away["returnAddress"] = json!("https://other.example.test/back");
    assert_eq!(
        world.server("CreateOnlinePayment", 7, away).await,
        Err("WLT-0002".to_owned())
    );
}

// Verifies: MER-045 (S, C).
#[tokio::test(flavor = "multi_thread")]
async fn the_page_of_a_payment_shows_the_way_back_only_at_its_end() {
    let world = opened("shop+key+order+paid").await;
    let open = || world.first("OpenCheckout", 1, json!({"address": ORDER}));
    let page = open().await.unwrap();
    assert!(page["checkout"].get("returnAddress").is_none());
    let mut paid = sale(Some(ORDER), 2000, Stand::Completed);
    paid.reference = Some(crate::seed::reference(2));
    world.moves(2, paid).await.unwrap();
    let page = open().await.unwrap();
    assert!(page["checkout"]["returnAddress"].is_string(), "{page}");
    assert!(!page.to_string().contains("pty_") && !page.to_string().contains("mov_"));
    let unknown = world
        .first(
            "OpenCheckout",
            2,
            json!({"address": ORDER.replace('w', "x")}),
        )
        .await;
    let world = opened("shop+link").await;
    let cancel = json!({"merchantId": MERCHANT, "linkId": crate::seed::LINK});
    world.does(ME, "CancelLink", 1, cancel).await.unwrap();
    let ended = world
        .first("OpenCheckout", 2, json!({"address": crate::seed::LINK}))
        .await;
    assert_eq!((unknown.clone(), true), (ended, unknown.is_err()));
}

fn paid() -> Sale {
    sale(Some(ORDER), 2000, Stand::Completed)
}

// Verifies: MER-095 (C, F), MER-088 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_notice_is_repeated_as_it_was_until_the_shop_takes_it() {
    let world = opened("shop+key+webhook+order").await;
    world.outside.state().status = 500;
    world.moves(2, paid()).await.unwrap();
    // A notice is due from the time of the database on.
    let real = world
        .db
        .ask("SELECT (extract(epoch FROM now()) * 1000)::bigint");
    let real = (real.parse::<i64>().unwrap() - crate::seed::NOW) / 1000 + 1;
    for at in [0, 59, 61, 200, 362, 1000, 5000].map(|at| at + real) {
        world.later(at);
        assert!(world.tends().await);
    }
    let sent = || -> Vec<String> {
        let state = world.outside.state();
        state
            .calls
            .iter()
            .filter(|c| c.starts_with("deliver"))
            .cloned()
            .collect()
    };
    assert_eq!(sent().len(), 3, "{:?}", sent());
    assert_eq!(
        world.db.ask("SELECT state FROM merchants.webhook_delivery"),
        "failed"
    );
    let ask = json!({"merchantId": MERCHANT, "webhookId": WEBHOOK});
    let done = world
        .does(ME, "RepeatNotices", 1, ask.clone())
        .await
        .unwrap();
    assert_eq!(done["repeated"], 1);
    world.outside.state().status = 204;
    assert!(world.tends().await && world.tends().await);
    let all = sent();
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|one| *one == all[0]), "{all:?}");
    assert!(!all[0].contains("pty_"));
    let done = world.does(ME, "RepeatNotices", 2, ask).await.unwrap();
    assert_eq!(done.get("repeated"), None);
}

// Verifies: MER-096 (S, I).
#[tokio::test(flavor = "multi_thread")]
async fn an_online_refund_is_sent_once_and_stays_within_the_payment() {
    let world = opened("shop+key+ordered+funds").await;
    let back = |reference: &str, amount| json!({"paymentId": ORDER, "amount": money(amount), "refundReference": reference});
    world.outside.state().silent.insert("send_refund");
    let _lost = world
        .server("RefundOnlinePayment", 1, back("R-1", 1500))
        .await;
    world.outside.state().silent.clear();
    assert_eq!(
        world
            .server("RefundOnlinePayment", 2, back("R-2", 501))
            .await,
        Err("WLT-1117".to_owned())
    );
    world
        .server("RefundOnlinePayment", 3, back("R-1", 1500))
        .await
        .unwrap();
    assert!(world.tends().await && world.tends().await);
    assert_eq!(world.asked("send_refund"), 1);
    assert_eq!(
        world.server("RefundOnlinePayment", 4, back("R-1", 1)).await,
        Err("WLT-2113".to_owned())
    );
    // Without the scope nothing is given back.
    world.by_hand(&[
        "SET LOCAL session_replication_role = replica".to_owned(),
        "UPDATE merchants.api_key SET scopes = '{read}'".to_owned(),
    ]);
    assert_eq!(
        world.server("RefundOnlinePayment", 5, back("R-3", 1)).await,
        Err(REFUSED.to_owned())
    );
}

// Verifies: MER-091 (S, I), MER-099 (C, S).
#[tokio::test(flavor = "multi_thread")]
async fn a_test_key_moves_no_money() {
    let world = opened("shop+key_test").await;
    let asks = |key, reference: &str, amount| {
        let ask = order(reference, amount);
        let world = &world;
        async move { world.server("CreateOnlinePayment", key, ask).await.unwrap() }
    };
    let (good, bad, open) = (
        asks(1, "T-1", 1000).await,
        asks(2, "T-2", 1001).await,
        asks(3, "T-3", 1002).await,
    );
    let state = |of: &Value| {
        let id = of["paymentId"].as_str().unwrap().to_owned();
        let world = &world;
        async move {
            let ask = json!({"paymentId": id});
            world.server("GetOnlinePayment", 9, ask).await.unwrap()["payment"]["state"].clone()
        }
    };
    let states = (state(&good).await, state(&bad).await, state(&open).await);
    assert_eq!(states.0, "MERCHANT_CODE_STATE_PAID");
    assert_ne!(states.1, "MERCHANT_CODE_STATE_PAID");
    assert_ne!(states.2, "MERCHANT_CODE_STATE_PAID");
    // Real money does not reach it, and it does not reach the records of real money.
    let id = good["paymentId"].as_str().unwrap();
    for link in [id, open["paymentId"].as_str().unwrap()] {
        let ask = sale(Some(link), 1000, Stand::Asking);
        assert!(world.claims(1, &ask).await.is_err());
    }
    let seen = world
        .does(ME, "ListPayments", 1, json!({"merchantId": MERCHANT}))
        .await
        .unwrap();
    assert_eq!(seen.get("payments"), None);
    let back = json!({"paymentId": id, "amount": money(1000), "refundReference": "R-1"});
    world.server("RefundOnlinePayment", 5, back).await.unwrap();
    assert!(world.tends().await);
    assert_eq!(
        world.asked("send_refund") + world.asked("errand"),
        0,
        "{:?}",
        world.outside.state().calls
    );
    assert_eq!(
        world.published("paymentReceived") + world.published("refundMade"),
        0
    );
}
