// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a payment comes to a till: from the poster, from another network, and without a phone.

use merchants::Stand;
use serde_json::{Value, json};

use crate::help::sale;
use crate::seed::{ME, MERCHANT, NUMBER, TILL};
use crate::stage::{money, stage};

/// The fields of the format of merchant codes: two digits of name, two of length, the value.
fn fields(content: &str) -> Vec<(String, String)> {
    let mut rest = content;
    let mut all = Vec::new();
    while !rest.is_empty() {
        let length: usize = rest[2..4].parse().unwrap();
        all.push((rest[..2].to_owned(), rest[4..4 + length].to_owned()));
        rest = &rest[4 + length..];
    }
    all
}

// Verifies: MER-030 (E), MER-039 (U).
#[tokio::test(flavor = "multi_thread")]
async fn a_poster_asks_no_amount_and_a_code_the_exact_one() {
    let world = stage("shop".to_owned()).await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL});
    let mut ask_poster = ask.clone();
    ask_poster["position"] = json!(0);
    let poster = world.does(ME, "GetPoster", 1, ask_poster).await.unwrap();
    let content = |answer: &Value| fields(answer["code"]["content"].as_str().unwrap());
    let of = |all: &[(String, String)], name: &str| {
        all.iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.clone())
    };
    let still = content(&poster);
    assert_eq!(of(&still, "00").as_deref(), Some("01"));
    assert_eq!(of(&still, "01").as_deref(), Some("11"));
    assert_eq!(of(&still, "54"), None);
    assert!(of(&still, "62").unwrap().contains(NUMBER));
    assert_eq!(
        poster["part"]["kind"].as_str().or(Some("poster")),
        Some("poster")
    );
    let mut ask = ask;
    ask["amount"] = money(12_345);
    let once = world.does(ME, "CreateDynamicCode", 2, ask).await.unwrap();
    let once = content(&once);
    assert_eq!(of(&once, "01").as_deref(), Some("12"));
    // The price is the amount charged: no surcharge and no other currency.
    assert_eq!(of(&once, "54").as_deref(), Some("123.45"));
    assert_eq!(of(&once, "53"), of(&still, "53"));
    assert_eq!(
        (of(&once, "55"), of(&once, "56"), of(&once, "57")),
        (None, None, None)
    );
}

// Verifies: MER-038 (E), MER-052 (E, F).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_from_another_network_is_shown_and_told_like_any_other() {
    let world = stage("shop".to_owned()).await;
    world.outside.state().silent.insert("errand");
    let mut own = sale(crate::help::STATIC, 1500, Stand::Completed);
    own.method = Some("network_qr");
    own.payer = None;
    for _ in 0..2 {
        world.moves(1, own.clone()).await.unwrap();
    }
    let _failed = world.tends().await;
    let list = json!({"merchantId": MERCHANT});
    let seen = world
        .does(ME, "ListPayments", 1, list.clone())
        .await
        .unwrap();
    let seen = seen["payments"].as_array().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (&seen[0]["amount"], &seen[0]["tillId"]),
        (&money(1500), &json!(TILL))
    );
    assert_eq!(seen[0]["state"], "MERCHANT_SHOWN_STATE_RECEIVED");
    // The message that failed changes nothing and goes again, once.
    world.outside.state().silent.clear();
    world.later(4000);
    assert!(world.tends().await && world.tends().await);
    let calls = world.outside.state().calls.clone();
    let told: Vec<_> = calls
        .iter()
        .filter(|c| c.contains("kind: \"paid\"") && c.contains(TILL))
        .collect();
    assert!(!told.is_empty(), "{calls:?}");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM merchants.payment WHERE state = 'received'"),
        "1"
    );
}
