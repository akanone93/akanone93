// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Strict reading, the order of values and the checks, without a database.

#![allow(clippy::unwrap_used)]

use configuration::checks::{Documents, all_of};
use configuration::json;
use configuration::values::{Level, Pack, Rule, Setting, resolve};
use serde_json::{Value, json};

const PACK: &str = r#"{"packVersion":"t.1","groups":{"limits":[
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"50000","direction":"max","verified":"no"},
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"5000","direction":"max","appliesFrom":"2027-03-01"}],
 "services":[{"key":"services.forbidden","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":["cash_out"],"direction":"set"}]}}"#;

fn set(entries: &[(&str, &str, Value)]) -> Documents {
    let one = |(k, n, v): &(&str, &str, Value)| (((*k).to_owned(), (*n).to_owned()), v.clone());
    entries.iter().map(one).collect()
}

fn found(documents: &Documents) -> Vec<String> {
    let pack = Pack::read(PACK.as_bytes()).unwrap();
    let (findings, _) = all_of("2027-01-01", &pack, documents);
    let text = |f: &configuration::checks::Finding| format!("{} {}", f.code, f.place);
    let own = findings.iter().filter(|f| f.code != "without_effect");
    own.map(text).collect()
}

// `CFG-114` as far as the check goes: it names every key without a reader and refuses no release.
#[test]
fn a_value_that_no_program_reads_is_named_as_without_effect() {
    let pack = Pack::read(PACK.as_bytes()).unwrap();
    let named = |key: &str| {
        let values = json!({"legalName": "A", "languages": ["en"], "values": {(key): 1}});
        let all = set(&[("institution", "default", values)]);
        let (found, _) = all_of("2027-01-01", &pack, &all);
        let place = format!("values.{key}");
        let mut own = found.into_iter().filter(|f| f.place == place);
        own.find(|f| f.code == "without_effect").map(|f| f.failed)
    };
    assert_eq!(named("dormancy.unclaimedYears"), Some(false));
    assert_eq!(named("liability.reportDays"), None);
}

// Verifies: CFG-001.
#[test]
fn a_hostile_document_is_not_read() {
    let deep = format!("{}{}", "{\"a\":".repeat(10_000), "}".repeat(10_000));
    let long = format!("{{\"a\":\"{}\"}}", "x".repeat(json::MAX_BYTES));
    let refused = [
        deep.as_str(),
        long.as_str(),
        r#"{"a":1,"a":2}"#,
        r#"{"a":{"b":1,"b":1}}"#,
        r#"{"a":1e400}"#,
        r#"{"a":1.5}"#,
        r#"{"a":9007199254740992}"#,
        r#"{"a":99999999999999999999999}"#,
        r#"{"a":null}"#,
        r#"{"a b":1}"#,
        r#"{"a":1}{}"#,
        "[1]",
    ];
    for text in refused {
        assert!(json::parse(text.as_bytes()).is_none(), "{text:.60}");
    }
    let value = json::parse(br#"{ "b" : [true, "x"], "a": -3 }"#).unwrap();
    assert_eq!(json::canonical(&value), r#"{"a":-3,"b":[true,"x"]}"#);
}

// Verifies: CFG-020, CFG-021.
#[test]
fn a_lower_level_counts_only_where_it_is_stricter() {
    let number = Setting::Number;
    let levels = [
        (Level::Country, number(100)),
        (Level::Institution, number(80)),
        (Level::Product, number(90)),
    ];
    let found = resolve(Rule::Max, levels).unwrap();
    assert_eq!(
        (found.value, found.origin),
        (number(80), Level::Institution)
    );
    assert_eq!(found.not_allowed, [Level::Product]);
    let found = resolve(
        Rule::Min,
        [
            (Level::Country, number(18)),
            (Level::Institution, number(16)),
        ],
    )
    .unwrap();
    assert_eq!(found.value, number(18));
}

// Verifies: CFG-023.
// Example: CFG-023/a.
#[test]
fn a_new_bound_of_the_pack_applies_from_its_date() {
    let pack = Pack::read(PACK.as_bytes()).unwrap();
    let all = set(&[(
        "institution",
        "default",
        json!({"values": {"limits.level1.dayMax": 10_000}}),
    )]);
    let at = |day| {
        configuration::checks::effective("limits.level1.dayMax", None, day, &pack, &all).unwrap()
    };
    assert_eq!(at("2027-02-28").value, Setting::Number(10_000));
    assert_eq!(at("2027-03-01").value, Setting::Number(5_000));
    assert_eq!(at("2027-03-01").not_allowed, [Level::Institution]);
}

// Verifies: CFG-022.
#[test]
fn a_pack_with_an_unknown_key_or_a_wrong_direction_is_refused() {
    for (key, direction) in [
        ("limits.level9.dayMax", "max"),
        ("limits.level1.dayMax", "min"),
    ] {
        let text = format!(
            r#"{{"packVersion":"t","groups":{{"g":[{{"key":"{key}","unit":"count","evidence":"defined","source":{{"title":"t","section":"s"}},"readOn":"2026-12-01","value":"1","direction":"{direction}"}}]}}}}"#
        );
        let faults = Pack::read(text.as_bytes()).unwrap_err();
        assert!(faults.iter().any(|f| f.contains(key)), "{faults:?}");
    }
}

// Verifies: CFG-030, CFG-033, CFG-035.
#[test]
fn every_finding_is_returned_with_its_place() {
    let grey = json!({"text": "#777777", "background": "#888888"});
    let black = json!({"text": "#000000", "background": "#ffffff"});
    let all = set(&[
        (
            "institution",
            "default",
            json!({"legalName": "A", "languages": ["en", "xx"],
            "values": {"limits.level1.dayMax": 60_000, "limits.unknown": 1, "agents.minAge": -1}}),
        ),
        (
            "brand",
            "default",
            json!({"names": {"en": "A"}, "light": [grey], "dark": [black], "more": 1,
            "logo": {"square": "s", "wide": "w", "monochrome": "m"}, "fonts": ["Inter"],
            "appIcon": "i", "store": {}, "support": {}, "imprint": "A"}),
        ),
        (
            "products",
            "p1",
            json!({"code": "p1", "names": {"en": "P", "xx": "P"},
            "refs": [{"kind": "limits", "name": "gone"}]}),
        ),
        (
            "features",
            "default",
            json!({"features": {"cash_out": {"on": true, "requires": ["agents"], "owner": "ops", "setting": true}}}),
        ),
        ("vouchers", "default", json!({})),
    ]);
    assert_eq!(
        found(&all),
        [
            "bound institution.default.values.limits.level1.dayMax",
            "contrast brand.default.light.0",
            "dependency features.default.cash_out",
            "forbidden_service features.default.cash_out",
            "out_of_range institution.default.values.agents.minAge",
            "reference products.p1.refs.0",
            "schema brand.default.more",
            "translation brand.default.names.xx",
            "unknown_key institution.default.values.limits.unknown",
            "unknown_kind vouchers.default.kind",
            "unverified institution.default.values.limits.level1.dayMax",
        ]
    );
}
