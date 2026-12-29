// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days from the `calendar` document (CFG-100, 101). Dates are `YYYY-MM-DD` of the
//! institution's time zone; the Gregorian date is the one that is stored and compared.

use jiff::civil::Date;
use kit_ids::{BusinessDate, BusinessZone, ClosingTime, Instant};
use serde_json::Value;

/// How far the next business day is searched.
const SEARCH_DAYS: usize = 400;

/// The word in place of a cut-off time for a network that works at every hour of every day.
pub const ALWAYS: &str = "always";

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

/// Whether a text is a cut-off time: `HH:MM`, or `always`.
pub(crate) fn is_cut_off(text: &str) -> bool {
    text == ALWAYS || ClosingTime::parse(text).is_ok()
}

/// The day on which money that leaves over this network at `now` is executed: today before its
/// cut-off time on a business day, otherwise the next business day. Nothing for a network
/// without a cut-off time, and where the calendar cannot be read.
#[must_use]
pub fn execution_day(
    calendar: &Value,
    zone: &BusinessZone,
    network: &str,
    now: Instant,
) -> Option<movement::ExecutionDay> {
    let cut = calendar.get("cutOffs")?.get(network)?.as_str()?;
    if cut == ALWAYS {
        return Some(movement::ExecutionDay::Today);
    }
    let (today, over) = zone.reached(now, ClosingTime::parse(cut).ok()?).ok()?;
    let today = today.to_string();
    if !over && day(calendar, &today)?.business {
        return Some(movement::ExecutionDay::Today);
    }
    let (next, _) = next_business_day(calendar, &today)?;
    let next = BusinessDate::parse(&next).ok()?;
    Some(movement::ExecutionDay::On(next))
}
