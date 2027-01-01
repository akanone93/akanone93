// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days from the `calendar` document (CFG-100, 101). Dates are `YYYY-MM-DD` of the
//! institution's time zone; the Gregorian date is the one that is stored and compared.

use std::collections::BTreeSet;

use jiff::civil::Date;
use kit_ids::{BusinessDate, BusinessZone, ClosingTime, Instant};
use serde_json::{Value, json};

use crate::checks::{self, Documents};
use crate::pack::Pack;
use crate::values::Setting;

/// How far the next business day is searched.
const SEARCH_DAYS: usize = 400;

/// The word in place of a cut-off time for a network that works at every hour of every day.
pub const ALWAYS: &str = "always";

/// The days without business in one place: those of the country, and beside them those of every
/// released `calendar`. No document takes a day of the country away (CFG-100).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rest {
    /// The days of the week, Monday being 1.
    pub weekend: BTreeSet<i8>,
    /// The holidays, as `YYYY-MM-DD`.
    pub holidays: BTreeSet<String>,
}

fn words(value: Option<Setting>) -> BTreeSet<String> {
    match value {
        Some(Setting::List(all)) => all,
        Some(Setting::Code(word)) => BTreeSet::from([word]),
        _ => BTreeSet::new(),
    }
}

impl Rest {
    /// What the pack and these documents say on a day; nothing if one of them names something
    /// that is no day.
    #[must_use]
    pub fn of(pack: &Pack, documents: &Documents, on: &str) -> Option<Self> {
        let law = |key| checks::effective(key, None, on, pack, documents).map(|found| found.value);
        Self::with(law("calendar.weekend"), law("holidays.list"), documents)
    }

    /// The same from the two values of the pack as they count on the day.
    #[must_use]
    pub fn with(
        weekend: Option<Setting>,
        holidays: Option<Setting>,
        documents: &Documents,
    ) -> Option<Self> {
        let weekend = words(weekend).into_iter();
        let weekend = weekend.map(|day| day.parse::<i8>().ok());
        let mut rest = Self {
            weekend: weekend.collect::<Option<_>>()?,
            holidays: words(holidays),
        };
        for (_, calendar) in documents.iter().filter(|((kind, _), _)| kind == "calendar") {
            for day in calendar.get("weekend")?.as_array()? {
                rest.weekend.insert(i8::try_from(day.as_i64()?).ok()?);
            }
            for holiday in calendar.get("holidays")?.as_array()? {
                rest.holidays
                    .insert(holiday.get("date")?.as_str()?.to_owned());
            }
        }
        let known = rest.weekend.iter().all(|day| (1..=7).contains(day))
            && rest.holidays.iter().all(|day| day.parse::<Date>().is_ok());
        known.then_some(rest)
    }

    /// This calendar with all of these days.
    pub(crate) fn within(&self, calendar: &Value) -> Value {
        let mut whole = calendar.clone();
        let holidays: Vec<Value> = self.holidays.iter().map(|d| json!({"date": d})).collect();
        if let Some(members) = whole.as_object_mut() {
            members.insert("weekend".to_owned(), json!(self.weekend));
            members.insert("holidays".to_owned(), json!(holidays));
        }
        whole
    }
}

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
