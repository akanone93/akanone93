// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days and features.

#![allow(clippy::unwrap_used)]

use configuration::calendar::{day, next_business_day};
use configuration::checks::Documents;
use configuration::features::{bucket, on};
use configuration::pack::Pack;
use serde_json::json;

// Verifies: CFG-100, CFG-101.
#[test]
fn weekends_and_holidays_are_skipped_and_an_empty_year_is_provisional() {
    let calendar =
        json!({"weekend": [5, 6], "holidays": [{"date": "2027-03-25"}, {"date": "2027-03-28"}]});
    let next = next_business_day(&calendar, "2027-03-24").unwrap();
    assert_eq!(next, ("2027-03-29".to_owned(), false));
    let unknown = day(&calendar, "2028-03-27").unwrap();
    assert!(unknown.business && unknown.provisional);
    assert_eq!(day(&calendar, "2027-02-30"), None);
    let never = json!({"weekend": [1, 2, 3, 4, 5, 6, 7], "holidays": []});
    assert_eq!(next_business_day(&never, "2027-01-01"), None);
}

// Verifies: CFG-065, CFG-071, CFG-072, CFG-075.
#[test]
fn a_feature_is_off_unless_it_and_all_it_needs_are_on_and_allowed() {
    let pack = Pack::read(include_bytes!("../../../../countries/xu/pack.json")).unwrap();
    let mut documents = Documents::new();
    documents.insert(
        ("features".to_owned(), "default".to_owned()),
        json!({"features": {
            "a": {"on": true}, "b": {"on": true, "requires": ["c"]}, "c": {"on": false},
            "d": {"on": true, "requires": ["e"]}, "e": {"on": true, "requires": ["d"]},
            "agents": {"on": true}
        }}),
    );
    let is_on = |f| on(f, &documents, &pack, "2027-01-01");
    assert!(is_on("a"));
    for off in ["b", "c", "d", "agents", "unknown"] {
        assert!(!is_on(off), "{off}");
    }
    let first = bucket("a", "pty_1");
    assert!(first < 10_000 && first == bucket("a", "pty_1"));
}
