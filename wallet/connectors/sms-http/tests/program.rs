// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program against a gateway for SMS in the test that speaks its JSON.
#![allow(
    unreachable_pub,
    missing_docs,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::indexing_slicing,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a failed step stops the test; the test starts programs and plays the other side"
)]

#[path = "../../../backend/kit/partner/tests/rig/mod.rs"]
mod rig;

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rig::{Outside, Rig, ahead, context};
use serde_json::{Value, json};

const BINARY: &str = env!("CARGO_BIN_EXE_connector-sms-http");
const SMS: &str = "connector.v1.MessageDeliveryService";

/// A gateway that keeps each message by its key.
fn gateway() -> Outside {
    let kept: Mutex<BTreeMap<String, Value>> = Mutex::default();
    Box::new(move |_, body| {
        let asked: Value = serde_json::from_slice(body).unwrap();
        let id = asked["id"].as_str().unwrap().to_owned();
        let mut kept = kept.lock().unwrap();
        if asked.get("to").is_some() {
            kept.entry(id.clone()).or_insert_with(|| asked.clone());
        }
        match asked["text"].as_str() {
            Some("lost") => return Err(json!({"written": true})),
            Some("stopped") => return Err(json!({"detail": "DETAIL_STOPPED"})),
            Some("blocked") => {
                let said = json!({"id": id, "state": "failed", "reason": "address_blocked"});
                return Ok((200, said.to_string().into_bytes()));
            }
            Some("broken") => return Ok((200, b"<html>".to_vec())),
            _ => {}
        }
        let state = if kept.contains_key(&id) {
            "queued"
        } else {
            "unknown"
        };
        let said = json!({"id": id, "state": state, "message": format!("G-{id}"), "parts": 1});
        Ok((200, said.to_string().into_bytes()))
    })
}

fn sms(key: &str, text: &str) -> Value {
    json!({"context": context(key), "message_id": "msg_1", "channel": "sms",
        "to": "+12025550123", "text": text, "data": [], "priority": "normal",
        "valid_until": ahead(60_000), "contains_code": false})
}

async fn send(rig: &Rig, key: &str, text: &str) -> Value {
    rig.ask((SMS, "Send"), &sms(key, text)).await.unwrap()
}

// Verifies: CNX-001, CNX-002, CNX-003, CNX-013, CNX-026.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_leaves_by_the_gate_alone_and_only_a_plain_answer_counts() {
    let mut rig = Rig::start(BINARY, "sms-way", gateway()).await;
    // Before its configuration the program sends nothing.
    let early = send(&rig, "k0", "early").await;
    assert_eq!(early["outcome"]["detail"], "DETAIL_CONFIG_UNKNOWN");
    let health = rig.common("CheckHealth", &json!({})).await.unwrap();
    assert_eq!(health["state"], "HEALTH_ANSWER_DOWN");
    assert_eq!(rig.heard(), Vec::<Value>::new());

    assert!(rig.configure(&json!({})).await);
    let health = rig.common("CheckHealth", &json!({})).await.unwrap();
    assert_eq!(health["state"], "HEALTH_ANSWER_OK");
    assert_eq!(health["gate"]["version"], "1.0.0");

    let done = send(&rig, "k1", "Hello 1").await;
    assert_eq!(done["outcome"]["class"], "ANSWER_CLASS_DONE");
    assert_eq!(done["outcome"]["externalRef"], "G-k1");
    assert_eq!(
        (&done["request_key"], &done["parts"]),
        (&json!("k1"), &json!(1))
    );
    // Neither number nor text stands in what is recorded.
    let record = done["outcome"]["messages"].to_string();
    assert!(!record.contains("2025550123") && !record.contains("Hello"));
    let heard = rig.heard();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0]["purpose"], "test");
    assert_eq!(heard[0]["requestKey"], "k1");

    for (key, text, class) in [
        ("k2", "blocked", "ANSWER_CLASS_REFUSED"),
        ("k3", "lost", "ANSWER_CLASS_UNKNOWN"),
        ("k4", "broken", "ANSWER_CLASS_UNKNOWN"),
        ("k5", "stopped", "ANSWER_CLASS_NOT_SENT"),
    ] {
        let answer = send(&rig, key, text).await;
        assert_eq!(answer["outcome"]["class"], class, "{text}");
    }

    // The message whose answer was lost is asked about and never sent again.
    rig.heard();
    let enquiry = json!({"context": context("k3"), "enquiredOperation": "Send", "enquiry": {
        "firstSentAt": ahead(-1_000), "lastSentAt": ahead(-1_000), "wasAccepted": false}});
    let found = rig.common("GetOutcome", &enquiry).await.unwrap();
    assert_eq!(found["outcome"]["class"], "ANSWER_CLASS_DONE");
    let mut early = enquiry.clone();
    early["context"]["requestKey"] = json!("k9");
    let not_yet = rig.common("GetOutcome", &early).await.unwrap();
    assert_eq!(not_yet["outcome"]["class"], "ANSWER_CLASS_UNKNOWN");
    early["enquiry"]["firstSentAt"] = json!(ahead(-90_000));
    early["enquiry"]["lastSentAt"] = json!(ahead(-90_000));
    let never = rig.common("GetOutcome", &early).await.unwrap();
    assert_eq!(never["outcome"]["detail"], "DETAIL_NOT_KNOWN");
    let heard = rig.heard();
    assert!(
        heard.iter().all(|one| one["operation"] == "GetOutcome"),
        "{heard:?}"
    );

    // No other program of the cell is heard.
    rig.calling_as("service-x");
    let other = rig.ask((SMS, "Send"), &sms("k6", "x")).await;
    assert!(other.is_err());
    assert_eq!(rig.heard(), Vec::<Value>::new());
}

// Verifies: CNX-004, CNX-005.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_written_for_this_program_changes_nothing() {
    let rig = Rig::start(BINARY, "sms-foreign", gateway()).await;
    for document in [
        json!({"connector_id": "b", "build_id": rig.build}),
        json!({"connector_id": "a", "build_id": "00"}),
        json!({"connector_id": "a"}),
        json!([]),
    ] {
        let body = json!({"configVersion": "c1", "document": document.to_string()});
        let answer = rig.common("Configure", &body).await.unwrap();
        assert_eq!(answer["state"], "CONFIGURE_STATE_INVALID", "{document}");
    }
    assert!(rig.configure(&json!({})).await);
    for (name, value) in [
        ("cell", json!("cel_01m8qedc00e008000000000002")),
        ("env", json!("ENV_LIVE")),
        ("connectorId", json!("b")),
        ("configVersion", json!("c2")),
        ("deadline", json!(ahead(-1))),
        ("requestKey", json!("")),
        ("instruction", json!("x")),
    ] {
        let mut body = sms("k1", "x");
        body["context"][name] = value;
        let answer = rig.ask((SMS, "Send"), &body).await.unwrap();
        assert_eq!(
            answer["outcome"]["class"], "ANSWER_CLASS_NOT_SENT",
            "{name}"
        );
    }
    let mut push = sms("k1", "x");
    push["channel"] = json!("push");
    let answer = rig.ask((SMS, "Send"), &push).await.unwrap();
    assert_eq!(answer["outcome"]["detail"], "DETAIL_REQUEST_INVALID");
    assert_eq!(rig.heard(), Vec::<Value>::new());
}

// Verifies: CNX-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_gateway_delays_no_other_message_and_no_check() {
    let rig = Rig::start(BINARY, "sms-slow", gateway()).await;
    assert!(rig.configure(&json!({})).await);
    rig.slow(1_000);
    let started = Instant::now();
    let rig = &std::sync::Arc::new(rig);
    let mut all = tokio::task::JoinSet::new();
    for number in 0..40 {
        let rig = rig.clone();
        all.spawn(async move { send(&rig, &format!("k{number}"), "x").await });
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let asked = Instant::now();
    let health = rig.common("CheckHealth", &json!({})).await.unwrap();
    assert_eq!(health["state"], "HEALTH_ANSWER_OK");
    assert!(rig.configure(&json!({})).await);
    assert!(asked.elapsed() < Duration::from_millis(600));
    while let Some(answer) = all.join_next().await {
        assert_eq!(answer.unwrap()["outcome"]["class"], "ANSWER_CLASS_DONE");
    }
    // One after the other they would take 40 seconds.
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(rig.heard().len(), 40);
}

// Verifies: CNX-012, CNX-013.
#[tokio::test(flavor = "multi_thread")]
async fn the_state_of_a_message_is_what_the_gateway_says() {
    let rig = Rig::start(BINARY, "sms-state", gateway()).await;
    assert!(rig.configure(&json!({})).await);
    send(&rig, "k1", "x").await;
    let status = async |key: &str, sent: i64| {
        let at = ahead(-sent);
        let body = json!({"context": context("q"), "enquiry": {"enquired_key": key,
            "enquired_number": 1, "first_sent_at": at, "last_sent_at": at,
            "was_accepted": false}});
        rig.ask((SMS, "GetStatus"), &body).await.unwrap()
    };
    let known = status("k1", 1_000).await;
    assert_eq!(known["state"], "queued");
    let not_yet = status("k2", 1_000).await;
    assert_eq!(not_yet["outcome"]["class"], "ANSWER_CLASS_UNKNOWN");
    let never = status("k2", 90_000).await;
    assert_eq!(never["outcome"]["class"], "ANSWER_CLASS_REFUSED");
    assert_eq!(never["outcome"]["externalCode"], "not_known");
}
