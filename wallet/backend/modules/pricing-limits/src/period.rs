// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Periods of limits: calendar periods in a time zone, rolling periods, and hours of the day.

use jiff::civil::{Date, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use kit_ids::Instant;

use crate::error::PricingError;

const RANGE: PricingError = PricingError::Request { field: "at" };

/// The time zone of an institution or of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalZone(TimeZone);

impl LocalZone {
    /// Looks up a zone by its exact IANA name.
    ///
    /// # Errors
    /// `Request` with the field `calendar.timeZone` for every other name.
    pub fn named(name: &str) -> Result<Self, PricingError> {
        let zone = TimeZone::get(name).ok();
        zone.filter(|zone| zone.iana_name() == Some(name) && name != "Etc/Unknown")
            .map(Self)
            .ok_or(PricingError::Request {
                field: "calendar.timeZone",
            })
    }

    /// A zone from its rule in the form of POSIX, for a pack whose zone has no IANA name.
    ///
    /// # Errors
    /// `Request` with the field `calendar.timeZone` for a rule that is not possible.
    pub fn with_rule(rule: &str) -> Result<Self, PricingError> {
        TimeZone::posix(rule)
            .map(Self)
            .map_err(|_| PricingError::Request {
                field: "calendar.timeZone",
            })
    }

    fn local(&self, at: Instant) -> ZonedDateTime {
        Timestamp::from(at).to_zoned_datetime(self.0.clone())
    }

    /// The first moment of a local day; later than 00:00 where the clock skips midnight.
    fn start_of(&self, day: Date) -> Result<Instant, PricingError> {
        let start = day
            .to_zoned_datetime(self.0.clone())
            .and_then(|start| start.start_of_day());
        start
            .map(|start| start.timestamp().into())
            .map_err(|_| RANGE)
    }

    /// The moment at which the clock shows this time on this day; the second one if it does so
    /// twice, so that hours that are shown again belong to the same window; after the gap if it
    /// never does.
    fn moment(&self, day: Date, time: Time) -> Result<Instant, PricingError> {
        let zoned = self
            .0
            .to_ambiguous_zoned_datetime(day.to_datetime(time))
            .later();
        zoned.map(|at| at.timestamp().into()).map_err(|_| RANGE)
    }
}

/// The period over which a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Period {
    /// One movement by itself.
    Movement,
    /// A full hour of the clock.
    Hour,
    /// From midnight to midnight.
    Day,
    /// Seven days from the first day of the week.
    Week,
    /// A calendar month.
    Month,
    /// A calendar year.
    Year,
    /// The last 24 hours.
    Rolling24h,
    /// The last 30 times 24 hours.
    Rolling30d,
    /// Without an end.
    Always,
}

impl Period {
    /// The name in documents and in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Movement => "movement",
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
            Self::Rolling24h => "rolling_24h",
            Self::Rolling30d => "rolling_30d",
            Self::Always => "always",
        }
    }

    /// The length of a rolling period in milliseconds.
    #[must_use]
    pub const fn rolling_millis(self) -> Option<i64> {
        match self {
            Self::Rolling24h => Some(86_400_000),
            Self::Rolling30d => Some(2_592_000_000),
            _ => None,
        }
    }
}

/// How an institution counts days and weeks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// The time zone of the institution.
    pub zone: LocalZone,
    /// The first day of the week, 1 for Monday to 7 for Sunday.
    week_starts_on: Weekday,
}

impl Calendar {
    /// A calendar whose week starts on this day, 1 for Monday to 7 for Sunday.
    ///
    /// # Errors
    /// `Request` for another number.
    pub fn new(zone: LocalZone, week_starts_on: i8) -> Result<Self, PricingError> {
        let week_starts_on =
            Weekday::from_monday_one_offset(week_starts_on).map_err(|_| PricingError::Request {
                field: "week_starts_on",
            })?;
        Ok(Self {
            zone,
            week_starts_on,
        })
    }

    /// A calendar with the value of `pricing.weekStart`: the English name of a day in small
    /// letters. Nothing stands for the default, monday.
    ///
    /// # Errors
    /// `Request` for another word.
    pub fn from_setting(zone: LocalZone, week_start: Option<&str>) -> Result<Self, PricingError> {
        const DAYS: [&str; 7] = [
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
        ];
        let name = week_start.unwrap_or("monday");
        let day = (1_i8..).zip(DAYS).find(|(_, day)| *day == name);
        let (number, _) = day.ok_or(PricingError::Request {
            field: "pricing.weekStart",
        })?;
        Self::new(zone, number)
    }

    /// The end of the calendar period in which the moment lies, or nothing for a period that
    /// does not end at a fixed moment. The end belongs to the next period.
    ///
    /// # Errors
    /// `Request` at the far end of the calendar.
    pub fn end_of(&self, period: Period, at: Instant) -> Result<Option<Instant>, PricingError> {
        let local = self.zone.local(at);
        let day = local.date();
        let next = match period {
            Period::Movement | Period::Rolling24h | Period::Rolling30d | Period::Always => {
                return Ok(None);
            }
            Period::Hour => return end_of_hour(&local, at).map(Some),
            Period::Day => day.tomorrow(),
            Period::Week => day.nth_weekday(1, self.week_starts_on),
            Period::Month => day.last_of_month().tomorrow(),
            Period::Year => day.last_of_year().tomorrow(),
        };
        self.zone.start_of(next.map_err(|_| RANGE)?).map(Some)
    }
}

/// An hour of the clock lasts 60 minutes, also the one that a change of the clock shows twice:
/// it then counts as two hours.
fn end_of_hour(local: &ZonedDateTime, at: Instant) -> Result<Instant, PricingError> {
    let time = local.time();
    let passed = i64::from(time.minute())
        .checked_mul(60_000)
        .and_then(|sum| sum.checked_add(i64::from(time.second()).checked_mul(1000)?))
        .and_then(|sum| sum.checked_add(i64::from(time.millisecond())))
        .ok_or(RANGE)?;
    let end = at
        .unix_millis()
        .checked_sub(passed)
        .and_then(|start| start.checked_add(3_600_000))
        .ok_or(RANGE)?;
    Instant::from_unix_millis(end).map_err(|_| RANGE)
}

/// Hours of the day at the place of the customer, for example from 20:00 to 06:00. The end does
/// not belong to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DayWindow {
    from: Time,
    to: Time,
}

impl DayWindow {
    /// Hours given as minutes after midnight. Refuses an empty window and minutes outside a day.
    ///
    /// # Errors
    /// `Request` with the field `limits.windows`.
    pub fn new(from_minute: u16, to_minute: u16) -> Result<Self, PricingError> {
        let refused = PricingError::Request {
            field: "limits.windows",
        };
        let time = |minutes: u16| {
            let hour = i8::try_from(minutes.checked_div(60)?).ok()?;
            let minute = i8::try_from(minutes.checked_rem(60)?).ok()?;
            Time::new(hour, minute, 0, 0).ok()
        };
        match (time(from_minute), time(to_minute)) {
            (Some(from), Some(to)) if from != to => Ok(Self { from, to }),
            _ => Err(refused),
        }
    }

    /// The minutes after midnight at which the window begins and ends.
    #[must_use]
    pub fn minutes(self) -> (i16, i16) {
        let minutes = |time: Time| {
            i16::from(time.hour())
                .saturating_mul(60)
                .saturating_add(i16::from(time.minute()))
        };
        (minutes(self.from), minutes(self.to))
    }

    pub(crate) fn has_same_end(self, other: Self) -> bool {
        self.to == other.to
    }

    fn holds(self, time: Time) -> bool {
        if self.from < self.to {
            self.from <= time && time < self.to
        } else {
            self.from <= time || time < self.to
        }
    }

    /// Whether every minute of the other window lies in this one.
    #[must_use]
    pub fn includes(self, other: Self) -> bool {
        let length = |from: Time, to: Time| {
            let (from, to) = Self { from, to }.minutes();
            to.saturating_sub(from).rem_euclid(1440)
        };
        let starts = length(self.from, other.from);
        starts.saturating_add(length(other.from, other.to)) <= length(self.from, self.to)
    }

    /// The end of the window that is open at this moment, or nothing outside its hours.
    ///
    /// # Errors
    /// `Request` at the far end of the calendar.
    pub fn end_of(self, zone: &LocalZone, at: Instant) -> Result<Option<Instant>, PricingError> {
        let local = zone.local(at);
        let time = local.time();
        if !self.holds(time) {
            return Ok(None);
        }
        let day = local.date();
        let ends = if time < self.to {
            Ok(day)
        } else {
            day.tomorrow()
        };
        let end = zone.moment(ends.map_err(|_| RANGE)?, self.to)?;
        Ok(Some(end))
    }
}
