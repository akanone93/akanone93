// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Dates and rhythms.

use alloc::format;
use alloc::string::{String, ToString as _};

use crate::Refusal;
use crate::words::Word;

/// A day of the Gregorian calendar, `2026-12-22`, from the year 1 to 9999. A day that does not
/// exist is refused.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// Refuses a day that does not exist.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, Refusal> {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let last = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        if (1..=9999).contains(&year) && (1..=last).contains(&day) {
            Ok(Self { year, month, day })
        } else {
            Err(Refusal::Content)
        }
    }
}

impl Word for Date {
    fn guess(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        Self::new(year, month, parts.next()?.parse().ok()?).ok()
    }

    fn write(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

codes! {
    /// How often a repeated payment is made.
    pub enum Rhythm {
        /// One time.
        Once = "once",
        /// Every day.
        Daily = "daily",
        /// Every week.
        Weekly = "weekly",
        /// Every second week.
        Biweekly = "biweekly",
        /// Every month.
        Monthly = "monthly",
        /// Every year.
        Yearly = "yearly",
        /// Without a fixed rhythm.
        Any = "any",
    }
}

/// Rhythm, number of executions and last day of repeated payments, `monthly;12;2027-12-31`. A
/// part that does not apply is `-`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    rhythm: Rhythm,
    times: Option<u32>,
    last_day: Option<Date>,
}

impl Schedule {
    /// Refuses zero executions, and a number for the rhythm `once`, which says it already.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(
        rhythm: Rhythm,
        times: Option<u32>,
        last_day: Option<Date>,
    ) -> Result<Self, Refusal> {
        if times == Some(0) || (rhythm == Rhythm::Once && times.is_some()) {
            return Err(Refusal::Content);
        }
        Ok(Self {
            rhythm,
            times,
            last_day,
        })
    }
}

impl Word for Schedule {
    fn guess(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, ';');
        let rhythm = Rhythm::guess(parts.next()?)?;
        let times = match parts.next()? {
            "-" => None,
            times => Some(times.parse().ok()?),
        };
        let last_day = match parts.next()? {
            "-" => None,
            day => Some(Date::guess(day)?),
        };
        Self::new(rhythm, times, last_day).ok()
    }

    fn write(&self) -> String {
        let times = self.times.map_or("-".into(), |times| times.to_string());
        let last_day = self.last_day.map_or("-".into(), |day| day.write());
        format!("{};{times};{last_day}", self.rhythm.write())
    }
}
