// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Dates and hours as a customer reads them (`RCH-020`–`RCH-022`). Dates are stored in the
//! Gregorian calendar; the other one is the calendar of thirteen months: twelve of thirty days
//! and a thirteenth of five, of six in the year before every fourth.

use kit_ids::CalendarDate;

use crate::format::{Formats, date};
use crate::{ReachCalendar, ReachError};

/// A day of the calendar of thirteen months that exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDate {
    year: i32,
    month: u8,
    day: u8,
}

/// Year, month and day of a Gregorian date.
fn parts(gregorian: CalendarDate) -> Option<(i64, i64, i64)> {
    let text = gregorian.to_string();
    let mut parts = text.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// The day number of a Gregorian date; noon of 1 January 4713 before our era is 0.
#[expect(clippy::arithmetic_side_effects, reason = "a year has four digits")]
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let a = (14 - month) / 12;
    let y = year + 4800 - a;
    let m = month + 12 * a - 3;
    day + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}

/// The day number of the first day of the first year of thirteen months.
const EPOCH: i64 = 1_724_221;

impl LocalDate {
    /// A date as it is typed.
    ///
    /// # Errors
    /// `None` for a day that the calendar does not have.
    #[must_use]
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let leap = year.checked_rem(4) == Some(3);
        let days = match month {
            1..=12 => 30,
            13 if leap => 6,
            13 => 5,
            _ => return None,
        };
        let sound = (1..=9000).contains(&year) && (1..=days).contains(&day);
        sound.then_some(Self { year, month, day })
    }

    /// Year, month and day.
    #[must_use]
    pub const fn parts(self) -> (i32, u8, u8) {
        (self.year, self.month, self.day)
    }

    /// The same day in the Gregorian calendar, which is what is stored.
    #[must_use]
    #[expect(clippy::arithmetic_side_effects, reason = "a year is at most 9000")]
    pub fn gregorian(self) -> Option<CalendarDate> {
        let (year, month, day) = (
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        );
        let number = EPOCH + 365 * (year - 1) + year / 4 + 30 * (month - 1) + day - 1;
        // Centuries of 146,097 days, then years of 1,461 days to four, counted from March.
        let shifted = number + 32044;
        let century = (4 * shifted + 3) / 146_097;
        let in_century = shifted - 146_097 * century / 4;
        let years = (4 * in_century + 3) / 1461;
        let in_year = in_century - 1461 * years / 4;
        let march = (5 * in_year + 2) / 153;
        let day = in_year - (153 * march + 2) / 5 + 1;
        let month = march + 3 - 12 * (march / 10);
        let year = 100 * century + years - 4800 + march / 10;
        CalendarDate::parse(&format!("{year:04}-{month:02}-{day:02}")).ok()
    }

    /// The day of this calendar for a stored date; nothing before its first year.
    #[must_use]
    #[expect(clippy::arithmetic_side_effects, reason = "a year has four digits")]
    pub fn of(gregorian: CalendarDate) -> Option<Self> {
        let (year, month, day) = parts(gregorian)?;
        let since = day_number(year, month, day) - (EPOCH - 365);
        if since < 365 {
            return None;
        }
        let r = since % 1461;
        let n = r % 365 + 365 * (r / 1460);
        let year = 4 * (since / 1461) + r / 365 - r / 1460;
        Self::new(
            i32::try_from(year).ok()?,
            u8::try_from(n / 30 + 1).ok()?,
            u8::try_from(n % 30 + 1).ok()?,
        )
    }
}

/// A date as a page or a document shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownDate {
    /// In the calendar of the customer.
    pub date: String,
    /// The Gregorian date that stands beside it.
    pub beside: Option<String>,
}

/// A stored date in the calendar of the customer. Where money, a due date or a contract depends
/// on it, the Gregorian date stands beside it.
///
/// # Errors
/// `TextIncomplete` where the date has no form in that calendar: nothing is shown.
pub fn show_date(
    gregorian: CalendarDate,
    calendar: ReachCalendar,
    matters: bool,
    formats: &Formats,
) -> Result<ShownDate, ReachError> {
    let missing = ReachError::TextIncomplete;
    let (year, month, day) = parts(gregorian).ok_or_else(|| missing.clone())?;
    let part = |n: i64| u8::try_from(n).unwrap_or_default();
    let year = i32::try_from(year).unwrap_or_default();
    let stored = date(year, part(month), part(day), formats);
    if calendar == ReachCalendar::Gregorian {
        return Ok(ShownDate {
            date: stored,
            beside: None,
        });
    }
    let (year, month, day) = LocalDate::of(gregorian).ok_or(missing)?.parts();
    Ok(ShownDate {
        date: date(year, month, day, formats),
        beside: matters.then_some(stored),
    })
}

/// A time of day as a region counts it, with the international time beside it where the count
/// differs: the local count begins six hours later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownTime {
    /// As the customer counts.
    pub time: String,
    /// The international time.
    pub beside: Option<String>,
}

/// An hour and minute, for contracts, receipts and limits of time (`RCH-022`); nothing for a
/// time that does not exist.
#[must_use]
pub fn show_time(hour: u8, minute: u8, counted_from_six: bool) -> Option<ShownTime> {
    if hour > 23 || minute > 59 {
        return None;
    }
    let international = format!("{hour:02}:{minute:02}");
    if !counted_from_six {
        return Some(ShownTime {
            time: international,
            beside: None,
        });
    }
    let local = hour.checked_add(18)?.checked_rem(12)?;
    let local = if local == 0 { 12 } else { local };
    Some(ShownTime {
        time: format!("{local}:{minute:02}"),
        beside: Some(international),
    })
}
