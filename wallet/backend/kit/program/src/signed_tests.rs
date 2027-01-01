// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(clippy::unwrap_used)]

use super::*;
use serde_json::json;

// Verifies: STF-032 (U), PRF-008 (U).
#[test]
fn the_form_of_a_request_is_flat_sorted_and_gives_the_request_again() {
    let whole = json!({
        "applicationId": "agt_1",
        "decision": "AGENT_DECISION_APPROVE",
        "amount": {"minorUnits": "500", "currencyCode": "ETB"},
        "evidence": ["b", "a"],
        "checks": [{"code": "visit", "passed": true}, {"code": "tax", "passed": false}],
    });
    let written = form(&whole).unwrap();
    assert_eq!(
        written,
        concat!(
            r#"{"amount.currencyCode":"ETB","amount.minorUnits":"500","applicationId":"agt_1","#,
            r#""checks.0.code":"visit","checks.0.passed":"true","checks.1.code":"tax","#,
            r#""checks.1.passed":"false","decision":"AGENT_DECISION_APPROVE","#,
            r#""evidence":["b","a"]}"#
        )
    );
    let again = request("agent.DecideApplication", written.as_bytes());
    assert_eq!(again.unwrap(), whole);
    // Without the table of the operation the mark is a text, and the module refuses it.
    let other = request("agent.Nothing", written.as_bytes()).unwrap();
    assert_eq!(other.pointer("/checks/0/passed"), Some(&json!("true")));
    // A flat request of texts is its own form, as the portal writes it.
    let flat = json!({"b": "2", "a": "1"});
    assert_eq!(form(&flat).unwrap(), r#"{"a":"1","b":"2"}"#);
}

// Verifies: STF-032 (U).
#[test]
fn a_long_list_keeps_its_order() {
    let checks: Vec<Value> = (0..12).map(|n| json!({"code": format!("c{n}")})).collect();
    let whole = json!({ "checks": checks });
    let written = form(&whole).unwrap();
    let again = request("agent.DecideApplication", written.as_bytes());
    assert_eq!(again.unwrap(), whole);
}

// Verifies: STF-032 (U).
#[test]
fn what_has_no_form_of_its_own_is_refused() {
    let mut deep = json!("x");
    for _ in 0..9 {
        deep = json!({ "a": deep });
    }
    let long = "x".repeat(LONGEST);
    for request in [
        json!([]),
        json!("a"),
        json!({"a": ""}),
        json!({"a": null}),
        json!({"a": []}),
        json!({"a": {}}),
        json!({"a": ["x", ""]}),
        json!({"a": ["x", ["y"]]}),
        json!({"a": ["x", {"b": "y"}]}),
        json!({"a.b": "x"}),
        json!({"": "x"}),
        json!({ "a": long }),
        deep,
    ] {
        assert_eq!(form(&request), None, "{request}");
    }
    for written in [
        "",
        "{}x",
        r#"{"b":"1","a":"2"}"#,
        r#"{"a":"1","a.b":"2"}"#,
        r#"{"a.1":"x"}"#,
        r#"{"a.0":"x"}"#,
        r#"{"a.00.b":"x"}"#,
        r#"{"a..b":"x"}"#,
        r#"{"a":1}"#,
    ] {
        assert_eq!(request("agent.X", written.as_bytes()), None, "{written}");
    }
    // A mark that is none.
    let mark = br#"{"cashGiven":"yes"}"#;
    assert_eq!(request("agent.DecideHandOver", mark), None);
}
