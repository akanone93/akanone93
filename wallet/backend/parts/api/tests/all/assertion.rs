// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use api::sealed::REFUSAL_LENGTH;
use api::{PublishedKeys, Registered, Request};
use gateway_sim::suite::request;
use gateway_sim::{Bank, Claims, Gateway, NOW, SimulatedPlatform, at};
use kit_errors::GeneralError;
use kit_ids::Instant;
use serde_json::json;
use std::sync::atomic::Ordering;

use crate::stage::{CHANGES, READS, Stage, all};

/// Sends one fresh call with an assertion that `change` has touched.
async fn changed(
    stage: &Stage,
    nonce: u64,
    change: impl FnOnce(&mut Claims),
) -> Result<(), GeneralError> {
    let (body, _) = stage.call(&stage.bank.make(READS, nonce));
    let mut claims = stage.platform.claims("AL2", request(&body), at(NOW));
    change(&mut claims);
    let assertion = stage.platform.sign(&claims);
    let found = stage.present(&assertion, &body, NOW).await;
    found.map(drop).map_err(|refused| {
        assert_eq!(refused.body.len(), REFUSAL_LENGTH);
        refused.code
    })
}

// Verifies: PLT-001, PLT-004.
#[tokio::test(start_paused = true)]
async fn an_assertion_with_one_wrong_claim_is_refused() {
    let stage = Stage::new();
    assert_eq!(changed(&stage, 1, |_| {}).await, Ok(()));
    let seconds = NOW / 1000;
    let cases: [(&str, serde_json::Value); 15] = [
        ("iss", json!("https://other.test")),
        ("aud", json!("another-cell")),
        ("org", json!("org-2")),
        ("app", json!("app-2")),
        ("env", json!("env-2")),
        ("al", json!("AL9")),
        ("sub", json!("")),
        ("jti", json!("")),
        ("rh", json!("another-request")),
        ("extra", json!("x")),
        // A session of a text channel is no phone.
        ("channel", json!("ussd")),
        ("factors", json!(["pin"])),
        ("exp", json!(seconds + 61)),
        ("iat", json!(seconds + 31)),
        ("exp", json!(seconds - 31)),
    ];
    for (nonce, (claim, value)) in (10_u64..).zip(cases) {
        let found = changed(&stage, nonce, |claims| {
            claims.payload[claim] = value.clone();
            if claim == "iat" {
                claims.payload["exp"] = json!(seconds + 60);
            }
            if claim == "exp" && value.as_i64() < Some(seconds) {
                claims.payload["iat"] = json!(seconds - 61);
            }
        })
        .await;
        assert_eq!(
            found,
            Err(GeneralError::NotAuthenticated),
            "{claim} {value}"
        );
    }
}

// Verifies: PLT-001.
#[tokio::test(start_paused = true)]
async fn a_clock_thirty_seconds_off_is_accepted_and_thirty_one_is_not() {
    let stage = Stage::new();
    let seconds = NOW / 1000;
    for (nonce, (made, accepted)) in
        (1_u64..).zip([(30, true), (31, false), (-89, true), (-90, false)])
    {
        let found = changed(&stage, nonce, |claims| {
            claims.payload["iat"] = json!(seconds + made);
            claims.payload["exp"] = json!(seconds + made + 60);
        })
        .await;
        assert_eq!(found.is_ok(), accepted, "{made}");
    }
}

// Verifies: PLT-001, PLT-081.
#[tokio::test(start_paused = true)]
async fn another_algorithm_type_key_or_request_is_refused() {
    let stage = Stage::new();
    let headers = [
        ("alg", "none"),
        ("alg", "HS256"),
        ("alg", "ES384"),
        ("typ", "plux-user+jwt"),
        ("typ", "JWT"),
        ("kid", "unknown"),
    ];
    for (nonce, (name, value)) in (1_u64..).zip(headers) {
        let found = changed(&stage, nonce, |claims| claims.header[name] = json!(value)).await;
        assert!(found.is_err(), "{name} {value}");
    }
    let found = changed(&stage, 20, |claims| claims.header["jwk"] = json!("own")).await;
    assert!(found.is_err());
    // A key of somebody else under the published name.
    let other = SimulatedPlatform::new();
    let (body, _) = stage.call(&stage.bank.make(READS, 30));
    let forged = other.assertion("AL2", request(&body), at(NOW)).unwrap();
    assert!(stage.present(&forged, &body, NOW).await.is_err());
    // An assertion about another request.
    for asked in [
        Request {
            method: "GET",
            ..request(&body)
        },
        Request {
            path: "/other",
            ..request(&body)
        },
        request(b"other body"),
    ] {
        let assertion = stage.platform.assertion("AL2", asked, at(NOW)).unwrap();
        assert!(stage.present(&assertion, &body, NOW).await.is_err());
    }
}

// Verifies: PLT-002.
#[tokio::test(start_paused = true)]
async fn an_assertion_id_counts_once() {
    let stage = Stage::new();
    let same = |claims: &mut Claims| claims.payload["jti"] = json!("one");
    assert!(changed(&stage, 1, same).await.is_ok());
    assert_eq!(
        changed(&stage, 2, same).await,
        Err(GeneralError::NotAuthenticated)
    );
}

// Verifies: PLT-002.
#[tokio::test(start_paused = true)]
async fn without_the_store_of_used_ids_nothing_that_changes_goes_on() {
    let stage = Stage::new();
    stage.bank.shared.down.store(true, Ordering::SeqCst);
    for (nonce, operation) in [(1, CHANGES), (2, READS)] {
        let (body, key) = stage.call(&stage.bank.make(operation, nonce));
        let refused = stage.through(&body, "AL2", NOW).await.unwrap_err();
        assert!(matches!(
            refused.code,
            GeneralError::DependencyUnavailable { .. }
        ));
        // Nothing is sealed under the key of a call that may be a replay.
        assert_eq!(key.open(&refused.body), None);
    }
}

// Verifies: PLT-003.
#[tokio::test(start_paused = true)]
async fn unknown_key_ids_ask_the_address_once_a_minute_and_a_set_lives_one_hour() {
    let stage = Stage::new();
    let reads = || stage.platform.reads.load(Ordering::SeqCst);
    let send = |nonce, now: i64, kid: &str| {
        let mut make = stage.bank.make(READS, nonce);
        make.made = now;
        let (body, _) = stage.call(&make);
        let mut claims = stage.platform.claims("AL2", request(&body), at(now));
        claims.header["kid"] = json!(kid);
        (stage.platform.sign(&claims), body)
    };
    let mut nonce = 0;
    let mut run = async |now: i64, kid: &str| {
        nonce += 1;
        let (assertion, body) = send(nonce, now, kid);
        stage.present(&assertion, &body, now).await.is_ok()
    };
    assert!(run(NOW, "assertion-1").await);
    assert!(run(NOW + 1000, "assertion-1").await);
    assert_eq!(reads(), 1);
    for flood in 0..50 {
        assert!(!run(NOW + 2000, &format!("unknown-{flood}")).await);
    }
    assert_eq!(reads(), 1);
    assert!(!run(NOW + 61_000, "unknown").await);
    assert!(!run(NOW + 62_000, "unknown").await);
    assert_eq!(reads(), 2);
    // Within one hour of the read at 61 s the kept set serves; after it, only a new one.
    stage.platform.down.store(true, Ordering::SeqCst);
    assert!(run(NOW + 3_600_000, "assertion-1").await);
    assert!(!run(NOW + 3_662_000, "assertion-1").await);
    assert_eq!(reads(), 3);
}

/// A platform whose published set names another purpose for its key.
#[derive(Clone)]
struct OtherPurpose(SimulatedPlatform, &'static str, &'static str);

impl PublishedKeys for OtherPurpose {
    async fn fetch(&self) -> Option<Vec<u8>> {
        let set = String::from_utf8(self.0.key_set()).unwrap();
        Some(set.replace(self.1, self.2).into_bytes())
    }
}

impl Gateway for OtherPurpose {
    fn registered(&self) -> Registered {
        self.0.registered()
    }

    fn assertion(&self, level: &str, asked: Request<'_>, now: Instant) -> Option<String> {
        self.0.assertion(level, asked, now)
    }
}

// Verifies: PLT-081, PLT-003.
#[tokio::test(start_paused = true)]
async fn a_published_key_of_another_purpose_checks_no_assertion() {
    for (from, to) in [
        (r#""use":"sig""#, r#""use":"enc""#),
        (r#""alg":"ES256""#, r#""alg":"ECDH-ES""#),
        (r#""crv":"P-256""#, r#""crv":"P-384""#),
    ] {
        let bank = Bank::new();
        let platform = OtherPurpose(SimulatedPlatform::new(), from, to);
        let api = bank.api(&platform, &all(), bank.config(&platform));
        let document = bank.document(&api, &[], NOW);
        let (body, _) = bank.call(&document, &bank.make(READS, 1));
        let assertion = platform.assertion("AL2", request(&body), at(NOW)).unwrap();
        let arrival = api::Arrival::Gateway {
            assertion: &assertion,
            request: request(&body),
        };
        assert!(api.decide(arrival, at(NOW)).await.is_err(), "{to}");
    }
}
