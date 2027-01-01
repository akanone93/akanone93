// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program against a screening service in the test that speaks its JSON.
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
    reason = "a failed step stops the test; the test starts programs and plays the other side"
)]

#[path = "../../../backend/kit/partner/tests/rig/mod.rs"]
mod rig;

use rig::{Outside, Rig, context};
use serde_json::{Value, json};

const BINARY: &str = env!("CARGO_BIN_EXE_connector-screening-http");

/// A service that finds everybody whose name holds `Listed`.
fn service() -> Outside {
    Box::new(|_, body| {
        let asked: Value = serde_json::from_slice(body).unwrap();
        let names = asked["names"].to_string();
        if names.contains("Broken") {
            return Ok((200, br#"{"result":"clear","hits":[]}"#.to_vec()));
        }
        let hits = if names.contains("Listed") {
            json!([{"list": "un", "entry": "E1", "kind": "sanction", "similarity": 990_000,
                "attributes": [{"name": "birth_date", "result": "missing"}],
                "fingerprint": "0".repeat(64)}])
        } else {
            json!([])
        };
        let result = if hits == json!([]) { "clear" } else { "hit" };
        let said = json!({"id": asked["id"], "subject": asked["subject"], "result": result,
            "hits": hits, "lists": [{"list": "un", "version": "7"}], "watched": asked["watch"]});
        Ok((200, said.to_string().into_bytes()))
    })
}

// Verifies: CNX-001, CNX-012, CNX-013.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_whole_answer_about_this_person_clears_anybody() {
    let rig = Rig::start(BINARY, "screening", service()).await;
    assert!(rig.configure(&json!({})).await);
    let screen = async |key: &str, name: &str| {
        let body = json!({"context": context(key), "subject_key": "s1", "watch": true,
            "person": {"kind": "person", "name": {"display": name}, "nationality": "XU"},
            "other_names": [{"display": "Second"}]});
        let at = ("connector.v1.ScreeningService", "ScreenParty");
        rig.ask(at, &body).await.unwrap()
    };
    let clear = screen("k1", "Test Person").await;
    assert_eq!(clear["outcome"]["class"], "ANSWER_CLASS_DONE", "{clear}");
    assert_eq!(clear["result"], "clear");
    assert_eq!(clear["list_versions"][0]["version"], "7");
    let hit = screen("k2", "Listed Person").await;
    assert_eq!(hit["result"], "hit");
    assert_eq!(hit["hits"][0]["entry_ref"], "E1");
    let broken = screen("k3", "Broken Person").await;
    assert_eq!(broken["outcome"]["class"], "ANSWER_CLASS_UNKNOWN");
    assert!(broken.get("result").is_none());
    // The names leave, and stand in no record.
    assert!(!hit["outcome"].to_string().contains("Listed"));
    assert_eq!(rig.heard().len(), 3);
}
