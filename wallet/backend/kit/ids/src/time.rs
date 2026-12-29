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

impl CalendarDate {
    /// The date this many days later, or earlier for a negative number.
    #[must_use]
    pub fn plus_days(self, days: i32) -> Option<Self> {
        let span = jiff::Span::new().try_days(days).ok()?;
        self.0.checked_add(span).ok().map(Self)
    }

    /// The day of the week, Monday being 1.
    #[must_use]
    pub fn weekday(self) -> i8 {
        self.0.weekday().to_monday_one_offset()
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

/// The local time at which the business date of an institution changes. A time before noon ends
/// the calendar day before, so that `00:00` is midnight; a time from noon on ends the same day.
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
    /// The first moment of a local day.
    #[must_use]
    pub fn starts(&self, day: CalendarDate) -> Option<Instant> {
        let start = ClosingTime(civil::Time::midnight());
        let start = self.moment_of(day.0, start).ok()?;
        Instant::from_unix_millis(start.as_millisecond()).ok()
    }

    /// The local date and the minute of the local day.
    #[must_use]
    pub fn local(&self, at: Instant) -> (CalendarDate, u16) {
        let local = Timestamp::from(at).to_zoned_datetime(self.0.clone());
        let hour = u16::from(local.hour().unsigned_abs());
        let minute = u16::from(local.minute().unsigned_abs());
        let minute = hour.saturating_mul(60).saturating_add(minute);
        (CalendarDate(local.date()), minute)
    }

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

    /// A zone as a country pack names it: by its IANA name, or by its rule in the form of POSIX
    /// where it has no name.
    ///
    /// # Errors
    /// `UnknownZone` for every other text.
    pub fn of_pack(text: &str) -> Result<Self, IdError> {
        Self::parse(text).or_else(|unknown| TimeZone::posix(text).map(Self).map_err(|_| unknown))
    }

    /// The business date of `at`. With a closing time before noon it is the calendar day on which
    /// the last closing time was reached, otherwise the day after that one. It never goes back as
    /// time goes on: a closing time that the clock skips takes effect after the gap, and one that
    /// it shows twice at the first time. Weekends and holidays are not considered.
    ///
    /// # Errors
    /// `Malformed` at the far ends of the calendar.
    pub fn business_date(
        &self,
        at: Instant,
        closing: ClosingTime,
    ) -> Result<BusinessDate, IdError> {
        let at = Timestamp::from(at);
        let local = at.to_zoned_datetime(self.0.clone()).date();
        // A clock that is set back can show the day before again after the closing time of the
        // next day, and a zone can leave out a whole day.
        let mut day = local.tomorrow().map_err(|_| IdError::Malformed)?;
        while at < self.moment_of(day, closing)? {
            day = day.yesterday().map_err(|_| IdError::Malformed)?;
        }
        if closing.0 >= civil::Time::constant(12, 0, 0, 0) {
            day = day.tomorrow().map_err(|_| IdError::Malformed)?;
        }
        Ok(BusinessDate(day))
    }

    /// The calendar day of `at` in this zone, and whether `time` of that day has been reached.
    ///
    /// # Errors
    /// `Malformed` at the far ends of the calendar.
    pub fn reached(&self, at: Instant, time: ClosingTime) -> Result<(BusinessDate, bool), IdError> {
        let at = Timestamp::from(at);
        let day = at.to_zoned_datetime(self.0.clone()).date();
        Ok((BusinessDate(day), at >= self.moment_of(day, time)?))
    }

    /// The moment at which the closing time of a calendar day is reached.
    fn moment_of(&self, day: civil::Date, closing: ClosingTime) -> Result<Timestamp, IdError> {
        self.0
            .to_ambiguous_zoned_datetime(day.to_datetime(closing.0))
            .compatible()
            .map(|at| at.timestamp())
            .map_err(|_| IdError::Malformed)
    }
}
