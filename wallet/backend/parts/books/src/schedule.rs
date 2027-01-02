// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The times of a schedule of payouts (settlement.md §2.1), in the local time of the institution:
//!
//! - `daily_0200`: each business day at 02:00;
//! - `weekly_5_1600`: Friday (Monday is 1) at 16:00;
//! - `monthly_15_0200`: the 15th day of the month, at most the 28th;
//! - `monthly_end_0200`: the last business day of the month.
//!
//! A day without business moves a weekly or monthly time to the next business day. Several times
//! are joined with `_and_`. Anything else is no schedule: it has no time, and nothing is guessed.

use kit_ids::{CalendarDate, Instant};
use standing::Place;

/// The times of one schedule; a day needs no more.
const MOST: usize = 8;
/// So many days without business in a row are a mistake, not a calendar.
const LONGEST_REST: u16 = 31;
const MINUTE: i64 = 60_000;

/// The days and hours of a place.
pub(crate) trait Days {
    fn business(&self, day: CalendarDate) -> bool;
    fn starts(&self, day: CalendarDate) -> Option<Instant>;
    fn now(&self, at: Instant) -> (CalendarDate, u16);
}

impl Days for Place {
    fn business(&self, day: CalendarDate) -> bool {
        Self::business(self, day)
    }
    fn starts(&self, day: CalendarDate) -> Option<Instant> {
        Self::starts(self, day)
    }
    fn now(&self, at: Instant) -> (CalendarDate, u16) {
        Self::now(self, at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Each,
    Weekday(i8),
    Day(u8),
    End,
}

/// A time of a schedule: the day and the minute of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Time {
    on: On,
    minute: u16,
}

fn digits(text: &str, length: usize) -> Option<u16> {
    let right = text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit());
    right.then(|| text.parse().ok())?
}

fn time(text: &str) -> Option<Time> {
    let (day, clock) = text.rsplit_once('_')?;
    let (hour, minute) = clock.split_at_checked(2)?;
    let (hour, minute) = (digits(hour, 2)?, digits(minute, 2)?);
    let on = match day.split_once('_') {
        None if day == "daily" => On::Each,
        Some(("weekly", day)) => {
            let day = i8::try_from(digits(day, 1)?).ok()?;
            (1..=7).contains(&day).then_some(On::Weekday(day))?
        }
        Some(("monthly", "end")) => On::End,
        Some(("monthly", day)) => {
            let day = u8::try_from(digits(day, 2)?).ok()?;
            (1..=28).contains(&day).then_some(On::Day(day))?
        }
        _ => return None,
    };
    let fits = hour < 24 && minute < 60;
    let minute = hour.checked_mul(60)?.checked_add(minute)?;
    fits.then_some(Time { on, minute })
}

fn times(schedule: &str) -> Option<Vec<Time>> {
    let all: Option<Vec<Time>> = schedule.split("_and_").map(time).collect();
    all.filter(|all| all.len() <= MOST)
}

/// The month and the day of a date.
fn parts(day: CalendarDate) -> Option<(String, u8)> {
    let text = day.to_string();
    let (month, day) = text.rsplit_once('-')?;
    Some((month.to_owned(), day.parse().ok()?))
}

/// Whether this business day stands for a named one: it is that day, or the first business day
/// after it.
fn stands_for(days: &impl Days, day: CalendarDate, named: impl Fn(CalendarDate) -> bool) -> bool {
    let mut at = day;
    for _ in 0..LONGEST_REST {
        if named(at) {
            return true;
        }
        let Some(before) = at.plus_days(-1) else {
            return false;
        };
        if days.business(before) {
            return false;
        }
        at = before;
    }
    false
}

fn last_of_month(days: &impl Days, day: CalendarDate) -> Option<bool> {
    let (month, _) = parts(day)?;
    let mut at = day.plus_days(1)?;
    while parts(at)?.0 == month {
        if days.business(at) {
            return Some(false);
        }
        at = at.plus_days(1)?;
    }
    Some(true)
}

impl On {
    fn holds(self, days: &impl Days, day: CalendarDate) -> bool {
        days.business(day)
            && match self {
                Self::Each => true,
                Self::Weekday(weekday) => stands_for(days, day, |at| at.weekday() == weekday),
                Self::Day(named) => {
                    stands_for(days, day, |at| parts(at).is_some_and(|(_, at)| at == named))
                }
                Self::End => last_of_month(days, day) == Some(true),
            }
    }
}

/// The moment at which the local clock of this day shows the minute, also on a day on which the
/// clock is put forward or back.
fn moment(days: &impl Days, day: CalendarDate, minute: u16) -> Option<Instant> {
    let start = days.starts(day)?.unix_millis();
    let plain = start.checked_add(i64::from(minute).checked_mul(MINUTE)?)?;
    let (shown_day, shown) = days.now(Instant::from_unix_millis(plain).ok()?);
    if shown_day != day {
        return None;
    }
    let off = i64::from(minute).checked_sub(i64::from(shown))?;
    Instant::from_unix_millis(plain.checked_add(off.checked_mul(MINUTE)?)?).ok()
}

/// The first time of the schedule after a moment, within so many days; nothing where it has none
/// or cannot be read.
pub(crate) fn next(
    days: &impl Days,
    schedule: &str,
    after: Instant,
    within_days: u32,
) -> Option<Instant> {
    let all = times(schedule)?;
    let (today, _) = days.now(after);
    for ahead in 0..=i32::try_from(within_days.min(366)).ok()? {
        let day = today.plus_days(ahead)?;
        let of_day = all.iter().filter(|time| time.on.holds(days, day));
        let found = of_day.filter_map(|time| moment(days, day, time.minute));
        if let Some(first) = found.filter(|at| *at > after).min() {
            return Some(first);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use kit_ids::BusinessZone;

    use super::*;

    /// A town with its weekend and one holiday.
    struct Town(BusinessZone, [i8; 2], &'static str);

    impl Days for Town {
        fn business(&self, day: CalendarDate) -> bool {
            !self.1.contains(&day.weekday()) && day.to_string() != self.2
        }
        fn starts(&self, day: CalendarDate) -> Option<Instant> {
            self.0.starts(day)
        }
        fn now(&self, at: Instant) -> (CalendarDate, u16) {
            self.0.local(at)
        }
    }

    fn town(zone: &str) -> Town {
        Town(BusinessZone::parse(zone).unwrap(), [6, 7], "2026-06-15")
    }

    fn of(town: &Town, schedule: &str, after: &str) -> Option<String> {
        let found = next(town, schedule, Instant::parse(after).unwrap(), 35);
        found.map(|at| at.to_string())
    }

    // Verifies: STL-002, STL-028.
    #[test]
    fn a_time_falls_on_its_day_or_the_next_business_day() {
        let town = town("UTC");
        // 2026-06-12 is a Friday and the Monday after it a holiday.
        for (schedule, after, found) in [
            ("daily_0200", "2026-06-12T01:00:00.000Z", "2026-06-12T02:00"),
            ("daily_0200", "2026-06-12T02:00:00.000Z", "2026-06-16T02:00"),
            (
                "weekly_5_1600",
                "2026-06-12T17:00:00.000Z",
                "2026-06-19T16:00",
            ),
            (
                "weekly_6_1600",
                "2026-06-12T17:00:00.000Z",
                "2026-06-16T16:00",
            ),
            (
                "monthly_13_0030",
                "2026-06-12T17:00:00.000Z",
                "2026-06-16T00:30",
            ),
            (
                "monthly_12_0030",
                "2026-06-12T17:00:00.000Z",
                "2026-07-13T00:30",
            ),
            (
                "monthly_end_0200",
                "2026-06-12T17:00:00.000Z",
                "2026-06-30T02:00",
            ),
            (
                "monthly_end_0200",
                "2026-07-31T17:00:00.000Z",
                "2026-08-31T02:00",
            ),
            (
                "daily_1400_and_daily_0200",
                "2026-06-12T03:00:00.000Z",
                "2026-06-12T14:00",
            ),
        ] {
            let at = of(&town, schedule, after).unwrap();
            assert!(at.starts_with(found), "{schedule} after {after}: {at}");
        }
    }

    // Verifies: STL-002.
    #[test]
    fn what_is_no_schedule_has_no_time() {
        let town = town("UTC");
        for wrong in [
            "",
            "daily",
            "daily_2400",
            "daily_0260",
            "daily_200",
            "daily_+200",
            "weekly_0_0200",
            "weekly_8_0200",
            "monthly_29_0200",
            "monthly_1_0200",
            "yearly_01_0200",
            "daily_0200_and_",
            "daily_0200_daily_0300",
        ] {
            assert_eq!(
                of(&town, wrong, "2026-06-12T01:00:00.000Z"),
                None,
                "{wrong}"
            );
        }
        let many = ["daily_0200"; 9].join("_and_");
        assert_eq!(of(&town, &many, "2026-06-12T01:00:00.000Z"), None);
        // A schedule without a date in the days ahead has none.
        let after = Instant::parse("2026-06-16T03:00:00.000Z").unwrap();
        assert!(next(&town, "monthly_15_0200", after, 7).is_none());
    }

    #[test]
    fn the_local_clock_counts_also_when_it_is_changed() {
        // The clock goes from 02:00 to 03:00 on Sunday 2026-03-29, and back on 2026-10-25.
        let town = Town(
            BusinessZone::of_pack("CET-1CEST,M3.5.0,M10.5.0/3").unwrap(),
            [5, 6],
            "2026-06-15",
        );
        let of = |after| of(&town, "daily_0800", after).unwrap();
        assert!(of("2026-03-28T23:30:00.000Z").starts_with("2026-03-29T06:00"));
        assert!(of("2026-10-24T22:30:00.000Z").starts_with("2026-10-25T07:00"));
    }
}
