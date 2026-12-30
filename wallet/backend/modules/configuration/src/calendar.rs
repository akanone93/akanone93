// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days from the `calendar` document (CFG-100, 101). Dates are `YYYY-MM-DD` of the
//! institution's time zone; the Gregorian date is the one that is stored and compared.

use jiff::civil::Date;
use serde_json::Value;

/// How far the next business day is searched.
const SEARCH_DAYS: usize = 400;

/// What the calendar says about a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    /// Whether it is a business day.
    pub business: bool,
    /// Whether the year has no holidays entered yet, so that only weekend days count.
    pub provisional: bool,
}

/// What the calendar says about a date; nothing for a text that is no date or a document that
/// names no valid weekend.
#[must_use]
pub fn day(calendar: &Value, date: &str) -> Option<Day> {
    let parsed: Date = date.parse().ok()?;
    let weekday = i64::from(parsed.weekday().to_monday_one_offset());
    let weekend = calendar.get("weekend")?.as_array()?;
    let resting = weekend.iter().any(|d| d.as_i64() == Some(weekday));
    let year = date.get(..4)?;
    let dates = calendar.get("holidays")?.as_array()?;
    let mut entered = dates
        .iter()
        .filter_map(|h| h.get("date").and_then(Value::as_str))
        .filter(|d| d.starts_with(year))
        .peekable();
    let provisional = entered.peek().is_none();
    let holiday = entered.any(|d| d == date);
    Some(Day {
        business: !resting && !holiday,
        provisional,
    })
}

/// The first business day after a date, and whether any date on the way was provisional.
#[must_use]
pub fn next_business_day(calendar: &Value, after: &str) -> Option<(String, bool)> {
    let mut date: Date = after.parse().ok()?;
    let mut provisional = false;
    for _ in 0..SEARCH_DAYS {
        date = date.tomorrow().ok()?;
        let found = day(calendar, &date.to_string())?;
        provisional |= found.provisional;
        if found.business {
            return Some((date.to_string(), provisional));
        }
    }
    None
}
