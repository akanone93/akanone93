// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calendar dates and the business date of an institution.

use std::fmt;

use jiff::{Timestamp, civil, tz::TimeZone};

use crate::{IdError, Instant};

/// Whether `text` has the shape of `pattern`, in which `0` stands for any digit.
fn shaped(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text.bytes().zip(pattern.bytes()).all(|(byte, want)| {
            if want == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == want
            }
        })
}

fn parse_date(text: &str) -> Result<civil::Date, IdError> {
    if !shaped(text, "0000-00-00") {
        return Err(IdError::Malformed);
    }
    text.parse().map_err(|_| IdError::Malformed)
}

/// A Gregorian date, `YYYY-MM-DD`, for dates of birth and due dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate(civil::Date);

impl CalendarDate {
    /// Reads `YYYY-MM-DD`.
    ///
    /// # Errors
    /// `Malformed` for another form or a day that does not exist.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        parse_date(text).map(Self)
    }
}

impl fmt::Display for CalendarDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The date to which an institution books, `YYYY-MM-DD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BusinessDate(civil::Date);

impl BusinessDate {
    /// Reads `YYYY-MM-DD`.
    ///
    /// # Errors
    /// `Malformed` for another form or a day that does not exist.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        parse_date(text).map(Self)
    }
}

impl fmt::Display for BusinessDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The local time at which the business date of an institution changes. `00:00` is midnight
/// at the end of the calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosingTime(civil::Time);

impl ClosingTime {
    /// Reads `HH:MM`.
    ///
    /// # Errors
    /// `Malformed` for another form or a time that does not exist.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        if !shaped(text, "00:00") {
            return Err(IdError::Malformed);
        }
        text.parse().map(Self).map_err(|_| IdError::Malformed)
    }
}

/// The time zone of an institution, from the database shipped with the release.
#[derive(Debug, Clone)]
pub struct BusinessZone(TimeZone);

impl BusinessZone {
    /// Looks up a zone by its exact IANA name.
    ///
    /// # Errors
    /// `UnknownZone` for every other name.
    pub fn parse(name: &str) -> Result<Self, IdError> {
        let zone = TimeZone::get(name).map_err(|_| IdError::UnknownZone)?;
        if zone.iana_name() != Some(name) || name == "Etc/Unknown" {
            return Err(IdError::UnknownZone);
        }
        Ok(Self(zone))
    }

    /// The business date of `at`: the local date, or the next one once that day's closing
    /// time has been reached. It never goes back as time goes on. A closing time that the
    /// clock skips takes effect after the gap, one that it shows twice at the first time.
    /// Weekends and holidays are not considered.
    ///
    /// # Errors
    /// `Malformed` at the far ends of the calendar.
    pub fn business_date(
        &self,
        at: Instant,
        closing: ClosingTime,
    ) -> Result<BusinessDate, IdError> {
        let at = Timestamp::from(at);
        let day = at.to_zoned_datetime(self.0.clone()).date();
        if closing.0 == civil::Time::midnight() {
            return Ok(BusinessDate(day));
        }
        let closes = self
            .0
            .to_ambiguous_zoned_datetime(day.to_datetime(closing.0))
            .compatible()
            .map_err(|_| IdError::Malformed)?;
        if at < closes.timestamp() {
            return Ok(BusinessDate(day));
        }
        day.tomorrow()
            .map(BusinessDate)
            .map_err(|_| IdError::Malformed)
    }
}
