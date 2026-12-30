// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::sync::Arc;

use api::{Arrival, Request};
use gateway_sim::suite::request;
use gateway_sim::{Gateway, Make, NOW, at};
use kit_errors::GeneralError;
use proofs::{Channel, SignInWay};

use crate::stage::{CHANGES, READS, Stage, all};

const HOUR: i64 = 3_600_000;

async fn second_at(stage: &Stage, nonce: u64, now: i64) -> Result<bool, GeneralError> {
    stage
        .api
        .turn_keys(stage.bank.service.as_ref(), at(now))
        .unwrap();
    let document = stage.bank.document(&stage.api, &[], now);
    let mut make = stage.bank.make(CHANGES, nonce);
    make.made = now;
    let (body, _) = stage.bank.call(&document, &make);
    let found = stage.second(&body, now).await;
    found
        .map(|forward| forward.reduced_caps)
        .map_err(|r| r.code)
}

// Verifies: PLT-074.
#[tokio::test(start_paused = true)]
async fn the_second_address_counts_the_last_level_for_a_day_with_reduced_caps() {
    let stage = Stage::new();
    let low = Err(GeneralError::AssuranceTooLow);
    assert_eq!(second_at(&stage, 1, NOW).await, low, "a phone nobody knows");
    let first = stage.send(&stage.bank.make(CHANGES, 2)).await.unwrap();
    assert!(!first.reduced_caps);
    assert_eq!(second_at(&stage, 3, NOW + HOUR).await, Ok(true));
    // A call by the second address renews nothing.
    assert_eq!(second_at(&stage, 4, NOW + 23 * HOUR).await, Ok(true));
    assert_eq!(second_at(&stage, 5, NOW + 24 * HOUR).await, low);
}

// Verifies: PLT-074, PLT-005.
#[tokio::test(start_paused = true)]
async fn a_lower_level_counts_even_when_its_call_is_refused() {
    let stage = Stage::new();
    stage.send(&stage.bank.make(CHANGES, 1)).await.unwrap();
    let (body, _) = stage.call(&stage.bank.make(CHANGES, 2));
    assert!(stage.through(&body, "AL1", NOW).await.is_err());
    let low = Err(GeneralError::AssuranceTooLow);
    assert_eq!(second_at(&stage, 3, NOW + 1000).await, low);
    stage.send(&stage.bank.make(CHANGES, 4)).await.unwrap();
    assert_eq!(second_at(&stage, 5, NOW + 1000).await, Ok(true));
}

// Verifies: PLT-070, PLT-074.
#[tokio::test(start_paused = true)]
async fn the_same_call_by_the_other_way_counts_once() {
    let stage = Stage::new();
    let (body, _) = stage.call(&stage.bank.make(CHANGES, 1));
    stage.through(&body, "AL2", NOW).await.unwrap();
    assert!(stage.second(&body, NOW + 5000).await.is_err());
    let (other, _) = stage.call(&stage.bank.make(CHANGES, 2));
    stage.second(&other, NOW).await.unwrap();
    assert!(stage.through(&other, "AL2", NOW).await.is_err());
}

// Verifies: PLT-070, PLT-002.
#[test]
fn the_same_call_at_two_instances_at_once_goes_on_once() {
    let stage = Stage::new();
    let second = stage
        .bank
        .api(&stage.platform, &all(), stage.bank.config(&stage.platform));
    let (body, _) = stage.call(&stage.bank.make(CHANGES, 1));
    let instances = Arc::new([stage.api, second]);
    let passed: usize = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..8)
            .map(|number| {
                let (instances, body) = (instances.clone(), body.clone());
                let platform = stage.platform.clone();
                scope.spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_time()
                        .build()
                        .unwrap();
                    let asked: Request<'_> = request(&body);
                    let assertion = platform.assertion("AL2", asked, at(NOW)).unwrap();
                    let arrival = Arrival::Gateway {
                        assertion: &assertion,
                        request: asked,
                    };
                    let decided = instances[number % 2].decide(arrival, at(NOW));
                    usize::from(runtime.block_on(decided).is_ok())
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).sum()
    });
    assert_eq!(passed, 1);
}

fn ussd(stage: &Stage, nonce: u64) -> Make {
    let mut make = stage.bank.make(READS, nonce);
    make.channel = Channel::Ussd;
    make.way = SignInWay::Pin;
    make
}

async fn direct(stage: &Stage, make: &Make) -> Result<bool, GeneralError> {
    let body = stage.bank.inner(make).write();
    let assertion = stage
        .platform
        .assertion("AL2", request(&body), at(NOW))
        .unwrap();
    let arrival = Arrival::Ussd {
        assertion: &assertion,
        request: request(&body),
    };
    let found = stage.api.decide(arrival, at(NOW)).await;
    found
        .map(|forward| forward.answer.is_none())
        .map_err(|refused| {
            assert_eq!(refused.body, Vec::<u8>::new());
            refused.code
        })
}

// Verifies: PLT-082.
#[tokio::test(start_paused = true)]
async fn ussd_reaches_only_the_operations_named_for_it_and_no_other_channel() {
    let none = Stage::new();
    let refused = direct(&none, &ussd(&none, 1)).await;
    assert_eq!(refused, Err(GeneralError::NotAllowed));
    let stage = Stage::with(|config| config.ussd = vec![READS.to_owned()]);
    assert_eq!(direct(&stage, &ussd(&stage, 1)).await, Ok(true));
    // A session of the app on the way of USSD, and one of USSD inside a seal.
    let app = stage.bank.make(READS, 2);
    assert_eq!(
        direct(&stage, &app).await,
        Err(GeneralError::NotAuthenticated)
    );
    let (body, _) = stage.call(&ussd(&stage, 3));
    assert!(stage.through(&body, "AL2", NOW).await.is_err());
}

// Verifies: PLT-002.
#[tokio::test(start_paused = true)]
async fn without_the_store_the_pages_of_ussd_change_nothing() {
    let stage = Stage::with(|config| config.ussd = vec![READS.to_owned(), CHANGES.to_owned()]);
    stage
        .bank
        .shared
        .down
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(direct(&stage, &ussd(&stage, 1)).await, Ok(true));
    let mut changing = ussd(&stage, 2);
    changing.op = CHANGES.to_owned();
    let found = direct(&stage, &changing).await;
    assert!(matches!(
        found,
        Err(GeneralError::DependencyUnavailable { .. })
    ));
}
