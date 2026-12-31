// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days and features.

#![allow(clippy::unwrap_used)]

use configuration::calendar::{Rest, day, execution_day, next_business_day};
use configuration::checks::{Documents, shape};
use configuration::features::{bucket, on};
use configuration::pack::Pack;
use kit_ids::{BusinessZone, Instant};
use serde_json::{Value, json};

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

/// The day of execution over a network, as text.
fn leaves(calendar: &Value, zone: &str, network: &str, now: &str) -> String {
    let zone = BusinessZone::parse(zone).unwrap();
    let now = Instant::parse(now).unwrap();
    match execution_day(calendar, &zone, network, now) {
        None => "refused".to_owned(),
        Some(movement::ExecutionDay::Today) => "today".to_owned(),
        Some(movement::ExecutionDay::On(date)) => date.to_string(),
    }
}

// Verifies: CFG-100, MOV-006.
#[test]
fn money_leaves_today_only_before_the_cut_off_of_its_network_on_a_business_day() {
    // UTC+3, weekend Saturday and Sunday, a holiday on Monday 2026-03-16.
    let calendar = json!({
        "weekend": [6, 7],
        "holidays": [{"date": "2026-03-16"}],
        "cutOffs": {"batch": "16:00", "early": "08:30", "instant": "always", "broken": "25:00"},
    });
    let zone = "Africa/Addis_Ababa";
    for (network, now, wanted) in [
        ("batch", "2026-03-12T12:59:59.999Z", "today"),
        ("batch", "2026-03-12T13:00:00.000Z", "2026-03-13"),
        ("early", "2026-03-12T05:29:59.999Z", "today"),
        ("early", "2026-03-12T05:30:00.000Z", "2026-03-13"),
        // It is Friday there already, before the cut-off.
        ("batch", "2026-03-12T21:30:00.000Z", "today"),
        ("batch", "2026-03-13T13:00:00.000Z", "2026-03-17"),
        ("batch", "2026-03-14T06:00:00.000Z", "2026-03-17"),
        ("batch", "2026-03-16T06:00:00.000Z", "2026-03-17"),
        ("instant", "2026-03-14T23:00:00.000Z", "today"),
        ("broken", "2026-03-12T06:00:00.000Z", "refused"),
        ("unknown", "2026-03-12T06:00:00.000Z", "refused"),
        ("", "2026-03-12T06:00:00.000Z", "refused"),
    ] {
        assert_eq!(
            leaves(&calendar, zone, network, now),
            wanted,
            "{network} {now}"
        );
    }
    // Without cut-off times, or without a day on which anybody works, nothing leaves.
    let none = json!({"weekend": [6, 7], "holidays": []});
    let never = json!({"weekend": [1, 2, 3, 4, 5, 6, 7], "holidays": [],
        "cutOffs": {"batch": "16:00"}});
    for calendar in [
        none,
        never,
        json!({}),
        json!({"cutOffs": {"batch": "16:00"}}),
    ] {
        let day = leaves(&calendar, zone, "batch", "2026-03-12T06:00:00.000Z");
        assert_eq!(day, "refused", "{calendar}");
    }
}

// Verifies: CFG-100.
#[test]
fn a_clock_that_is_changed_moves_no_cut_off_twice() {
    let calendar = json!({"weekend": [], "holidays": [], "cutOffs": {"n": "02:30"}});
    for (now, wanted) in [
        // The clock goes forward over 02:30: it is reached right after the gap.
        ("2026-03-29T00:59:59.999Z", "today"),
        ("2026-03-29T01:30:00.000Z", "2026-03-30"),
        // The clock goes back and shows 02:30 twice: the first time counts.
        ("2026-10-25T00:29:59.999Z", "today"),
        ("2026-10-25T00:30:00.000Z", "2026-10-26"),
        ("2026-10-25T01:15:00.000Z", "2026-10-26"),
    ] {
        assert_eq!(
            leaves(&calendar, "Europe/Berlin", "n", now),
            wanted,
            "{now}"
        );
    }
}

// Verifies: CFG-100.
#[test]
fn a_calendar_with_a_cut_off_that_nobody_can_read_is_refused() {
    let with = |time: &str| {
        let mut found = Vec::new();
        let calendar = json!({"weekend": [6], "holidays": [], "cutOffs": {"batch": time}});
        shape("calendar", "default", &calendar, &mut found);
        found.into_iter().map(|one| one.place).collect::<Vec<_>>()
    };
    for good in ["16:00", "00:00", "always"] {
        assert_eq!(with(good), Vec::<String>::new(), "{good}");
    }
    for bad in ["16", "4 pm", "24:00", "16:00:00", "never", "16:00Z"] {
        assert_eq!(with(bad), ["calendar.default.cutOffs.batch"], "{bad}");
    }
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

// Verifies: CFG-100 (U).
#[test]
fn no_document_takes_a_day_of_the_country_away() {
    let entry = |key: &str, value: &Value, direction: &str| {
        json!({"key": key, "unit": "list", "evidence": "defined", "value": value,
            "source": {"title": "t", "section": "s"}, "readOn": "2026-01-01",
            "direction": direction})
    };
    let pack = json!({"packVersion": "t.1", "groups": {
        "calendar": [entry("calendar.weekend", &json!(["7"]), "fixed")],
        "holidays": [entry("holidays.list", &json!(["2027-01-01"]), "set")]}});
    let pack = Pack::read(pack.to_string().as_bytes()).unwrap();
    let rest = |calendars: &[Value]| {
        let named = calendars.iter().enumerate();
        let documents: Documents = named
            .map(|(at, one)| (("calendar".to_owned(), format!("c{at}")), one.clone()))
            .collect();
        Rest::of(&pack, &documents, "2027-01-01")
    };
    let of = |weekend: &[i8], holidays: &[&str]| Rest {
        weekend: weekend.iter().copied().collect(),
        holidays: holidays.iter().map(|day| (*day).to_owned()).collect(),
    };
    assert_eq!(rest(&[]), Some(of(&[7], &["2027-01-01"])));
    let own = json!({"weekend": [6], "holidays": [{"date": "2027-05-03", "name": {}}]});
    let both = of(&[6, 7], &["2027-01-01", "2027-05-03"]);
    assert_eq!(rest(std::slice::from_ref(&own)), Some(both.clone()));
    let second = json!({"weekend": [], "holidays": []});
    assert_eq!(rest(&[own, second]), Some(both));
    // A day that does not exist is an error and not a day of business.
    for bad in [
        json!({"weekend": [8], "holidays": []}),
        json!({"weekend": [6], "holidays": [{"date": "2027-02-30", "name": {}}]}),
        json!({"weekend": [6]}),
    ] {
        assert_eq!(rest(std::slice::from_ref(&bad)), None, "{bad}");
    }
}
