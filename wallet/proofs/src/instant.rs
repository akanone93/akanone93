// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::format;
use alloc::string::String;

use crate::Refusal;
use crate::words::Word;

const DAY: u64 = 86_400_000;
const LAST: u64 = 253_402_300_799_999;

/// A moment in UTC with milliseconds, from 1970 to 9999, written as `2026-12-22T09:15:04.120Z`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Instant(u64);

impl Instant {
    /// The moment so many milliseconds after the start of 1970. Refuses years after 9999.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub const fn from_millis(millis: u64) -> Result<Self, Refusal> {
        if millis > LAST {
            Err(Refusal::Content)
        } else {
            Ok(Self(millis))
        }
    }

    /// Milliseconds since the start of 1970.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// Milliseconds since an earlier moment; nothing if that moment is later.
    #[must_use]
    pub const fn since(self, earlier: Self) -> Option<u64> {
        self.0.checked_sub(earlier.0)
    }
}

impl Word for Instant {
    /// Reads the digits at their places. A day or hour that does not exist is written back
    /// differently, and [`Word::read`] refuses it.
    fn guess(text: &str) -> Option<Self> {
        let number = |from, to| text.get(from..to)?.parse::<u64>().ok();
        let days = days(number(0, 4)?, number(5, 7)?, number(8, 10)?)?;
        let time = [
            (number(11, 13)?, 3_600_000),
            (number(14, 16)?, 60_000),
            (number(17, 19)?, 1000),
        ];
        let start = days.checked_mul(DAY)?.checked_add(number(20, 23)?)?;
        let millis = time.iter().try_fold(start, |sum, (count, unit)| {
            sum.checked_add(count.checked_mul(*unit)?)
        })?;
        Self::from_millis(millis).ok()
    }

    fn write(&self) -> String {
        let (year, month, day) = date(self.0 / DAY);
        let (hour, minute) = (self.0 / 3_600_000 % 24, self.0 / 60_000 % 60);
        let (second, milli) = (self.0 / 1000 % 60, self.0 % 1000);
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
    }
}

/// Days from 1970-01-01 to this date, counted in years that start in March, so that the leap day
/// is the last day of its year.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the first line keeps every step within range"
)]
fn days(year: u64, month: u64, day: u64) -> Option<u64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leap_days = year / 4 - year / 100 + year / 400;
    Some(year * 365 + leap_days + (153 * month + 2) / 5 + day - 1 - 719_468)
}

/// The date so many days after 1970-01-01, the reverse of [`days`].
#[expect(
    clippy::arithmetic_side_effects,
    reason = "an instant ends with the year 9999"
)]
const fn date(days: u64) -> (u64, u64, u64) {
    let days = days + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (year * 365 + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let year = era * 400 + year;
    if month < 10 {
        (year, month + 3, day)
    } else {
        (year + 1, month - 9, day)
    }
}
