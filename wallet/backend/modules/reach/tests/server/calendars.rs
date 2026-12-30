// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Dates of both calendars, hours, names and addresses.

use std::collections::BTreeMap;

use kit_ids::CalendarDate;
use reach::ReachCalendar;
use reach::calendar::{LocalDate, show_date, show_time};
use reach::format::Formats;
use reach::forms::{AddressPart, check_address, check_name};

fn day(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

// Verifies: RCH-021. A day that the calendar does not have is refused, in the thirteenth month
// too.
#[test]
fn only_days_that_exist_are_taken() {
    for (year, month, date) in [(2019, 13, 6), (2018, 13, 5), (2018, 12, 30), (1, 1, 1)] {
        let local = LocalDate::new(year, month, date).unwrap();
        assert_eq!(LocalDate::of(local.gregorian().unwrap()), Some(local));
    }
    for (year, month, date) in [
        (2018, 13, 6),
        (2019, 13, 7),
        (2019, 14, 1),
        (2019, 1, 31),
        (2019, 0, 1),
        (2019, 1, 0),
        (0, 1, 1),
    ] {
        assert_eq!(
            LocalDate::new(year, month, date),
            None,
            "{year}-{month}-{date}"
        );
    }
    assert_eq!(LocalDate::of(day("0001-01-01")), None);
}

// Verifies: RCH-020.
// Example: RCH-020/a.
#[test]
fn a_due_date_has_the_stored_date_beside_it() {
    let formats = Formats::default();
    let due = day("2027-09-12");
    let shown = show_date(due, ReachCalendar::Local, true, &formats).unwrap();
    assert_eq!(shown.date, "01/01/2020");
    assert_eq!(shown.beside.as_deref(), Some("12/09/2027"));
    let eve = show_date(day("2027-09-11"), ReachCalendar::Local, false, &formats).unwrap();
    assert_eq!((eve.date.as_str(), eve.beside), ("06/13/2019", None));
    let plain = show_date(due, ReachCalendar::Gregorian, true, &formats).unwrap();
    assert_eq!((plain.date.as_str(), plain.beside), ("12/09/2027", None));
    let mut date = day("2024-01-01");
    for _ in 0..1500 {
        let local = LocalDate::of(date).unwrap();
        assert_eq!(local.gregorian(), Some(date));
        let (year, month, last) = local.parts();
        let next = LocalDate::new(year, month, last + 1)
            .or_else(|| LocalDate::new(year, month + 1, 1))
            .or_else(|| LocalDate::new(year + 1, 1, 1))
            .unwrap();
        date = next.gregorian().unwrap();
    }
}

// Verifies: RCH-022.
#[test]
fn hours_counted_from_six_stand_beside_the_international_time() {
    for (hour, local) in [
        (6, "12:05"),
        (7, "1:05"),
        (18, "12:05"),
        (0, "6:05"),
        (23, "5:05"),
    ] {
        let shown = show_time(hour, 5, true).unwrap();
        assert_eq!(shown.time, local, "{hour}");
        assert_eq!(shown.beside, Some(format!("{hour:02}:05")));
    }
    assert_eq!(show_time(13, 0, false).unwrap().beside, None);
    assert_eq!(show_time(24, 0, true), None);
    assert_eq!(show_time(1, 60, false), None);
}

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

// Verifies: RCH-023.
#[test]
fn a_single_name_is_enough_and_no_postcode_is_demanded_without_one() {
    let parts = ["given", "father", "grandfather"];
    assert!(check_name(&parts, &values(&[("given", "Al")])).is_ok());
    let long = "a".repeat(200);
    assert!(check_name(&parts, &values(&[("given", &long)])).is_ok());
    for refused in [
        values(&[("given", "A")]),
        values(&[("given", "  \u{202e} ")]),
        values(&[("given", &long), ("father", "b")]),
        values(&[("family", "Ada")]),
    ] {
        assert!(check_name(&parts, &refused).is_err(), "{refused:?}");
    }
    let part = |code: &str, required| AddressPart {
        code: code.to_owned(),
        required,
    };
    let form = [part("town", true), part("postcode", true)];
    let town = values(&[("town", "North")]);
    assert!(check_address(&form, false, &town).is_ok());
    assert!(check_address(&form, true, &town).is_err());
    assert!(check_address(&form, false, &values(&[])).is_err());
    assert!(check_address(&form, false, &values(&[("state", "x")])).is_err());
}
