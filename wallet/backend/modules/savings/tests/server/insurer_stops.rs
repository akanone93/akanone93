// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every flow of insurance, stopped at each of its boundaries and repeated: one effect.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use savings::{ClaimReport, InsurerPayment, InsurerReference};
use serde_json::json;

use crate::outside::{wallet, xaf};
use crate::world::World;

/// Stops the next call at the boundary of this number; whether there was one.
#[expect(
    clippy::disallowed_methods,
    reason = "a program that stops is a task that dies"
)]
async fn stopped<F>(world: &Arc<World>, step: i64, call: F) -> bool
where
    F: Future<Output = ()> + Send + 'static,
{
    world.stop.0.store(step, Ordering::SeqCst);
    let broke = tokio::spawn(call).await.is_err();
    world.stop.0.store(0, Ordering::SeqCst);
    broke
}

async fn call(world: Arc<World>, name: &'static str, key: u32, request: serde_json::Value) {
    world.approved(name, key, request).await.unwrap();
}

async fn pay(world: Arc<World>, claim: String) {
    let payment = InsurerPayment {
        payment_ref: "p1".to_owned(),
        reference: InsurerReference::Claim(claim),
        amount: xaf(700),
    };
    let mut context = world.context();
    world
        .module
        .insurer_paid(&mut context, payment)
        .await
        .unwrap();
}

/// Buys, agrees to renewal, claims, is paid and cancels; one flow stops at `step`.
async fn through(flow: usize, step: i64) -> bool {
    let world = Arc::new(World::new().await);
    let mut broke = false;
    let ask = json!({"insurerCode": "sample", "productCode": "sample"});
    let quote = world.me("QuotePolicy", 1, ask).await.unwrap();
    let sale = json!({"quoteRef": quote["quote"]["quoteRef"], "disclosureVersion": 1,
        "autoRenew": false, "sourceWalletId": wallet("01").to_string()});
    if flow == 0 {
        broke = stopped(
            &world,
            step,
            call(world.clone(), "BuyPolicy", 2, sale.clone()),
        )
        .await;
    }
    let bought = world.approved("BuyPolicy", 2, sale).await.unwrap();
    let policy = bought["policy"]["id"].as_str().unwrap().to_owned();
    let consent = json!({"policyId": policy, "autoRenew": true});
    if flow == 1 {
        let first = call(world.clone(), "SetAutoRenew", 3, consent.clone());
        broke = stopped(&world, step, first).await;
    }
    call(world.clone(), "SetAutoRenew", 3, consent).await;
    let claimed = json!({"policyId": policy, "eventDate": "2026-12-01",
        "answersRef": "nte_01m8qedc00e008000000000001", "photoRefs": []});
    if flow == 2 {
        let first = call(world.clone(), "FileClaim", 4, claimed.clone());
        broke = stopped(&world, step, first).await;
    }
    let filed = world.me("FileClaim", 4, claimed).await.unwrap();
    let claim = filed["claim"]["id"].as_str().unwrap().to_owned();
    world
        .module
        .outside()
        .state()
        .insurer
        .decide(&claim, ClaimReport::Accepted, Some(700));
    if flow == 3 {
        broke = stopped(&world, step, pay(world.clone(), claim.clone())).await;
    }
    pay(world.clone(), claim).await;
    let cancel = json!({"policyId": policy});
    if flow == 4 {
        let first = call(world.clone(), "CancelPolicy", 5, cancel.clone());
        broke = stopped(&world, step, first).await;
    }
    call(world.clone(), "CancelPolicy", 5, cancel).await;
    let states = world.db.ask(
        "SELECT (SELECT string_agg(state, ',') FROM savings.policy) || ' '
             || (SELECT string_agg(state, ',') FROM savings.claim) || ' '
             || (SELECT string_agg(state, ',') FROM savings.insurer_payment)",
    );
    assert_eq!(states, "cancelled paid paid", "flow {flow} step {step}");
    let outside = world.module.outside().state();
    assert_eq!(
        outside.balance(wallet("01")),
        95_700,
        "flow {flow} step {step}"
    );
    assert_eq!((outside.insurer.purchases, outside.insurer.files), (1, 1));
    assert!(outside.mandates.is_empty(), "flow {flow} step {step}");
    broke
}

// Verifies: SAV-062, SAV-063, SAV-064, SAV-065.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_boundary_of_insurance_leaves_one_effect() {
    for flow in 0..5 {
        let mut step = 1;
        while through(flow, step).await {
            step += 1;
        }
        assert!(step > 3, "too few boundaries in flow {flow}: {step}");
    }
}
