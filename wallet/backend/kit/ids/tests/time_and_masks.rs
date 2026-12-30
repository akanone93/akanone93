// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Instants, business dates around midnight and summer time, and masks.
#![allow(clippy::unwrap_used)]

use kit_ids::{
    BusinessDate, BusinessZone, CalendarDate, Clock, ClosingTime, FixedClock, IdError, Instant,
    mask_account, mask_card, mask_name, mask_phone,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

fn date(zone: &str, closing: &str, at: &str) -> String {
    let clock = FixedClock::new(Instant::parse(at).unwrap());
    BusinessZone::parse(zone)
        .unwrap()
        .business_date(clock.now(), ClosingTime::parse(closing).unwrap())
        .unwrap()
        .to_string()
}

#[test]
fn the_business_date_changes_at_midnight_or_closing_time_of_the_zone() {
    let cases = [
        (
            "Africa/Addis_Ababa",
            "00:00",
            "2026-12-31T20:59:59.999Z",
            "2026-12-31",
        ),
        (
            "Africa/Addis_Ababa",
            "00:00",
            "2026-12-31T21:00:00.000Z",
            "2027-01-01",
        ),
        (
            "Africa/Addis_Ababa",
            "18:00",
            "2026-12-22T14:59:59.999Z",
            "2026-12-22",
        ),
        (
            "Africa/Addis_Ababa",
            "18:00",
            "2026-12-22T15:00:00.000Z",
            "2026-12-23",
        ),
        (
            "Asia/Kathmandu",
            "00:00",
            "2026-03-01T18:14:59.999Z",
            "2026-03-01",
        ),
        (
            "Asia/Kathmandu",
            "00:00",
            "2026-03-01T18:15:00.000Z",
            "2026-03-02",
        ),
        (
            "Pacific/Kiritimati",
            "00:00",
            "2026-03-01T10:00:00.000Z",
            "2026-03-02",
        ),
        (
            "America/New_York",
            "00:00",
            "2026-03-01T04:59:59.999Z",
            "2026-02-28",
        ),
        // Summer time begins in London: 18:00 local is an hour earlier in UTC.
        (
            "Europe/London",
            "18:00",
            "2026-03-28T17:59:59.999Z",
            "2026-03-28",
        ),
        (
            "Europe/London",
            "18:00",
            "2026-03-29T17:00:00.000Z",
            "2026-03-30",
        ),
        // The clock skips 01:00 to 02:00: a closing at 01:30 takes effect at 02:30 local.
        (
            "Europe/London",
            "01:30",
            "2026-03-29T01:29:59.999Z",
            "2026-03-28",
        ),
        (
            "Europe/London",
            "01:30",
            "2026-03-29T01:30:00.000Z",
            "2026-03-29",
        ),
        // The clock shows 01:00 to 02:00 twice: the date changes once and does not go back.
        (
            "Europe/London",
            "01:30",
            "2026-10-25T00:29:59.999Z",
            "2026-10-24",
        ),
        (
            "Europe/London",
            "01:30",
            "2026-10-25T00:30:00.000Z",
            "2026-10-25",
        ),
        (
            "Europe/London",
            "01:30",
            "2026-10-25T01:10:00.000Z",
            "2026-10-25",
        ),
    ];
    for (zone, closing, at, want) in cases {
        assert_eq!(date(zone, closing, at), want, "{zone} {closing} {at}");
    }
}

#[test]
fn a_closing_time_before_noon_ends_the_day_before() {
    let zone = "Africa/Addis_Ababa";
    for (closing, local, want) in [
        // The two sentences of the document, at both of their ends.
        ("02:00", "2026-12-22T22:59:59.999Z", "2026-12-22"),
        ("02:00", "2026-12-22T23:00:00.000Z", "2026-12-23"),
        ("02:00", "2026-12-23T07:00:00.000Z", "2026-12-23"),
        ("02:00", "2026-12-23T22:59:59.999Z", "2026-12-23"),
        ("02:00", "2026-12-23T23:00:00.000Z", "2026-12-24"),
        ("18:00", "2026-12-22T14:59:59.999Z", "2026-12-22"),
        ("18:00", "2026-12-22T15:00:00.000Z", "2026-12-23"),
        ("18:00", "2026-12-23T14:59:59.999Z", "2026-12-23"),
        // The border between the two is noon.
        ("00:01", "2026-12-23T07:00:00.000Z", "2026-12-23"),
        ("11:59", "2026-12-23T08:58:59.999Z", "2026-12-22"),
        ("11:59", "2026-12-23T08:59:00.000Z", "2026-12-23"),
        ("12:00", "2026-12-23T08:59:59.999Z", "2026-12-23"),
        ("12:00", "2026-12-23T09:00:00.000Z", "2026-12-24"),
        ("23:59", "2026-12-23T07:00:00.000Z", "2026-12-23"),
    ] {
        assert_eq!(date(zone, closing, local), want, "{closing} {local}");
    }
}

#[test]
fn a_clock_set_back_or_forward_over_the_closing_time_changes_the_date_once() {
    for (zone, closing, at, want) in [
        // At 00:01 the clock went back to 23:01 of the day before.
        (
            "America/St_Johns",
            "00:00",
            "2010-11-07T02:29:59.999Z",
            "2010-11-06",
        ),
        (
            "America/St_Johns",
            "00:00",
            "2010-11-07T02:30:00.000Z",
            "2010-11-07",
        ),
        (
            "America/St_Johns",
            "00:00",
            "2010-11-07T02:31:00.000Z",
            "2010-11-07",
        ),
        (
            "America/St_Johns",
            "00:00",
            "2010-11-07T03:30:00.000Z",
            "2010-11-07",
        ),
        // The whole 30 December 2011 was left out.
        (
            "Pacific/Apia",
            "00:00",
            "2011-12-30T09:59:59.999Z",
            "2011-12-29",
        ),
        (
            "Pacific/Apia",
            "00:00",
            "2011-12-30T10:00:00.000Z",
            "2011-12-31",
        ),
        (
            "Pacific/Apia",
            "02:00",
            "2011-12-30T11:59:59.999Z",
            "2011-12-29",
        ),
        (
            "Pacific/Apia",
            "02:00",
            "2011-12-30T12:00:00.000Z",
            "2011-12-31",
        ),
    ] {
        assert_eq!(date(zone, closing, at), want, "{zone} {closing} {at}");
    }
}

#[test]
fn unknown_zones_dates_and_times_are_refused() {
    for name in ["", "Mars/Olympus", "europe/london", "+03:00", "Etc/Unknown"] {
        assert_eq!(
            BusinessZone::parse(name).err(),
            Some(IdError::UnknownZone),
            "{name}"
        );
    }
    for text in [
        "2026-12-22T09:15:04Z",
        "2026-12-22T09:15:04.120+00:00",
        "2026-12-22 09:15:04.120Z",
        "2026-12-31T23:59:60.000Z",
        "2026-02-29T00:00:00.000Z",
    ] {
        let read = Instant::parse(text).map_err(IdError::from);
        assert_eq!(read, Err(IdError::Malformed), "{text}");
    }
    for text in ["2026-2-01", "2026-02-29", "20260201", "2026-02-01Z"] {
        assert!(CalendarDate::parse(text).is_err() && BusinessDate::parse(text).is_err());
    }
    for text in ["24:00", "9:00", "09:00:00"] {
        assert!(ClosingTime::parse(text).is_err(), "{text}");
    }
    assert_eq!(
        CalendarDate::parse("2028-02-29").unwrap().to_string(),
        "2028-02-29"
    );
}

// Verifies: ARC-056.
#[test]
fn masks_have_the_documented_form_and_hide_short_values() {
    let shown = |m: Result<kit_ids::Masked, IdError>| m.unwrap().to_string();
    assert_eq!(shown(mask_phone("+251911223334")), "+251 91• ••• •34");
    assert_eq!(shown(mask_phone("+12025550143")), "+1 20• ••• ••43");
    assert_eq!(shown(mask_phone("+4412345678")), "+44 12• ••• 78");
    assert_eq!(shown(mask_account("1000 2000 4821")), "•••• 4821");
    assert_eq!(shown(mask_account("1234567")), "••••");
    assert_eq!(shown(mask_card("4821")), "•••• 4821");
    assert_eq!(shown(mask_name("Alemu  Bekele")), "Al• Be•");
    assert_eq!(shown(mask_name("Al B \u{202E}Tesfaye")), "A• • Te•");
}

// Verifies: ARC-056.
#[test]
fn characters_that_are_not_seen_take_no_place_in_a_mask() {
    for unseen in [
        '\u{ad}',
        '\u{34f}',
        '\u{61c}',
        '\u{115f}',
        '\u{1160}',
        '\u{180e}',
        '\u{200b}',
        '\u{202e}',
        '\u{2069}',
        '\u{206f}',
        '\u{3164}',
        '\u{fe0f}',
        '\u{feff}',
        '\u{ffa0}',
        '\u{e0001}',
        '\u{e007f}',
    ] {
        let name = format!("{unseen}A{unseen}lemu");
        assert_eq!(mask_name(&name).unwrap().to_string(), "Al•", "{unseen:?}");
        let only = unseen.to_string().repeat(3);
        assert_eq!(mask_name(&only), Err(IdError::Malformed), "{unseen:?}");
    }
}

// Verifies: ARC-056.
#[test]
fn masks_refuse_what_they_do_not_know() {
    for text in ["251911223334", "+0911223334", "+251 911223334", "+1234567"] {
        assert!(mask_phone(text).is_err(), "{text}");
    }
    assert!(mask_account("").is_err() && mask_account("12/34").is_err());
    assert!(mask_card("4111111111111111").is_err() && mask_card("482").is_err());
    assert!(mask_name(" \u{200F} ").is_err());
}

#[test]
fn a_local_day_starts_when_its_clock_says_so() {
    let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
    let day = CalendarDate::parse("2026-03-01").unwrap();
    let start = zone.starts(day).unwrap();
    assert_eq!(start.to_string(), "2026-02-28T21:00:00.000Z");
    assert_eq!(zone.local(start), (day, 0));
    // The clocks went forward at midnight, so that this day began at one.
    let zone = BusinessZone::parse("America/Santiago").unwrap();
    let day = CalendarDate::parse("2026-09-06").unwrap();
    let start = zone.starts(day).unwrap();
    assert_eq!(zone.local(start), (day, 60));
    // Sunday is the last day of the week.
    assert_eq!(day.weekday(), 7);
    assert_eq!(day.plus_days(-6).unwrap().weekday(), 1);
    let last = CalendarDate::parse("9999-12-31").unwrap();
    assert!(last.plus_days(1).is_none());
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(9),
        failure_persistence: None,
        ..Config::default()
    })]

    #[test]
    fn instants_round_trip(millis in 0_i64..4_000_000_000_000) {
        let at = Instant::from_unix_millis(millis).unwrap();
        prop_assert_eq!(Instant::parse(&at.to_string()), Ok(at));
    }

    #[test]
    fn the_business_date_never_goes_back(
        start in 1_700_000_000_000_i64..1_900_000_000_000, step in 0_i64..200_000_000,
        hour in 0_u8..24, zone in prop::sample::select(vec![
            "Europe/London", "Australia/Lord_Howe", "America/Santiago", "Africa/Casablanca",
        ]),
        minute in prop::sample::select(vec!["00", "30"]),
    ) {
        let zone = BusinessZone::parse(zone).unwrap();
        let closing = ClosingTime::parse(&format!("{hour:02}:{minute}")).unwrap();
        let at = |m| zone.business_date(Instant::from_unix_millis(m).unwrap(), closing).unwrap();
        prop_assert!(at(start) <= at(start.saturating_add(step)));
    }

    // Verifies: ARC-056.
    #[test]
    fn a_masked_phone_keeps_at_most_four_digits_of_the_number(digits in "[1-9][0-9]{7,14}") {
        let masked = mask_phone(&format!("+{digits}")).unwrap().to_string();
        let national = masked.split_once(' ').unwrap().1;
        prop_assert!(national.chars().filter(char::is_ascii_digit).count() <= 4);
    }
}
