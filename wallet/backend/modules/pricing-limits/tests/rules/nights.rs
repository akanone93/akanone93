// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits that hold for hours of the night.

use std::collections::BTreeMap;

use pricing_limits::{
    Calendar, CounterBook, DayWindow, Finding, Limit, LimitHours, LimitRules, LimitSet, LocalZone,
    Packs, Period, Personal, PlaceRules, Reached, ReferenceRates,
};

use crate::limits::{Bank, check, country};
use crate::support::{allowed, at, code, currency, finding, limit, limit_set, movement, units};

/// Unionland: 1,000.00 for each night from 20:00 to 06:00; the customer may begin at 22:00.
fn night() -> Limit {
    Limit {
        currency: Some(currency("USD")),
        hours: Some(LimitHours {
            hours: DayWindow::new(20 * 60, 6 * 60).unwrap(),
            choices: vec![DayWindow::new(22 * 60, 6 * 60).unwrap()],
        }),
        ..limit("night", Period::Day, 100_000)
    }
}

fn union_bank() -> Bank {
    let zone = |rule| LocalZone::with_rule(rule).unwrap();
    let place = |rule| PlaceRules {
        zone: zone(rule),
        ..country(vec![night()])
    };
    let places = BTreeMap::from([
        (code("XU-A"), place("<-05>5<-04>,M10.1.0/0,M4.1.0/0")),
        (code("XU-B"), place("<-08>8<-07>,M10.1.0/0,M4.1.0/0")),
    ]);
    let packs = Packs::new(code("XU-A"), places).unwrap();
    let calendar = Calendar::new(zone("<-05>5<-04>,M10.1.0/0,M4.1.0/0"), 7).unwrap();
    let set = LimitSet {
        own_currency: currency("USD"),
        ..limit_set(Vec::new())
    };
    let products = [allowed("p2p_transfer", "USD", (1, 100_000_000))];
    Bank {
        rules: LimitRules::check(set, &products, packs, calendar).unwrap(),
        rates: ReferenceRates::default(),
        book: CounterBook::default(),
        personal: Personal::default(),
    }
}

fn send_from(bank: &mut Bank, place: &str, amount: i64, time: &str) -> Result<(), Reached> {
    let mut request = movement("p2p_transfer", units("USD", amount), time);
    request.source.as_mut().unwrap().places.customer = Some(code(place));
    request.receiver = None;
    bank.take(&request)
}

// XU-09.
// Verifies: PRL-054.
#[test]
fn a_night_is_that_of_the_place_of_the_customer() {
    let mut bank = union_bank();
    // In January 20:00 in B is 03:00 the next day in universal time, when it is 23:00 in A.
    let mut in_b = |amount, time| send_from(&mut bank, "XU-B", amount, time);
    assert_eq!(in_b(500_000, "2027-01-11T02:59:59.999Z"), Ok(()));
    assert_eq!(in_b(100_000, "2027-01-11T03:00:00.000Z"), Ok(()));
    let resets_at = at("2027-01-11T13:00:00.000Z");
    let refused = Reached::Amount {
        remaining: units("USD", 0),
        resets_at,
    };
    assert_eq!(in_b(1, "2027-01-11T12:59:59.999Z"), Err(refused));
    assert_eq!(in_b(500_000, "2027-01-11T13:00:00.000Z"), Ok(()));
}

// XU-10.
// Verifies: PRL-054.
#[test]
fn other_hours_never_open_a_second_allowance_for_the_same_night() {
    let mut bank = union_bank();
    let mut night = |time| send_from(&mut bank, "XU-A", 60_000, time);
    assert_eq!(night("2027-01-11T00:30:00.000Z"), Ok(()));
    bank.personal.hours = vec![(code("night"), DayWindow::new(22 * 60, 6 * 60).unwrap())];
    let mut night = |time| send_from(&mut bank, "XU-A", 60_000, time);
    assert_eq!(
        night("2027-01-11T01:59:00.000Z"),
        Ok(()),
        "21:59 is outside the chosen hours"
    );
    assert!(
        night("2027-01-11T02:00:00.000Z").is_err(),
        "the first movement still counts"
    );
}

// Verifies: PRL-054.
#[test]
fn hours_with_another_end_are_no_choice() {
    let mut limit = night();
    let hours = limit.hours.as_mut().unwrap();
    hours.choices.push(DayWindow::new(22 * 60, 7 * 60).unwrap());
    let found = finding(check(Vec::new(), country(vec![limit])).map(|_| ()));
    assert_eq!(found, Finding::Value(code("night")));
}
