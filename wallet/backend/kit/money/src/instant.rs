// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Moments in time.
//!
//! The type stands in this crate because a rate ends at a moment, and because `kit-ids` needs the
//! amounts of this crate for its codes. `kit-ids` gives it on under its own name, together with
//! the clock, dates and time zones.

use std::error::Error;
use std::fmt;

use jiff::Timestamp;

/// The form of the text; `0` stands for any digit.
const FORM: &str = "0000-00-00T00:00:00.000Z";

/// The refusal of a text or number that names no moment. It says nothing about the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAnInstant;

impl fmt::Display for NotAnInstant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the value is not a moment in the required form")
    }
}

impl Error for NotAnInstant {}

/// A moment in UTC, to the millisecond.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(Timestamp);

impl Instant {
    /// The instant so many milliseconds after the start of 1970.
    ///
    /// # Errors
    ///
    /// [`NotAnInstant`] outside the range of the calendar.
    pub fn from_unix_millis(millis: i64) -> Result<Self, NotAnInstant> {
        Timestamp::from_millisecond(millis)
            .map(Self)
            .map_err(|_| NotAnInstant)
    }

    /// Milliseconds since the start of 1970.
    #[must_use]
    pub fn unix_millis(self) -> i64 {
        self.0.as_millisecond()
    }

    /// Reads exactly the form `2026-12-22T09:15:04.120Z`.
    ///
    /// # Errors
    ///
    /// [`NotAnInstant`] for another form or a moment that does not exist.
    pub fn parse(text: &str) -> Result<Self, NotAnInstant> {
        let digits_only = text
            .bytes()
            .zip(FORM.bytes())
            .all(|(byte, want)| match want {
                b'0' => byte.is_ascii_digit(),
                sign => byte == sign,
            });
        if text.len() != FORM.len() || !digits_only {
            return Err(NotAnInstant);
        }
        let read = Self(text.parse().map_err(|_| NotAnInstant)?);
        // A leap second would be silently moved; only text that is written back is taken.
        if read.to_string() == text {
            Ok(read)
        } else {
            Err(NotAnInstant)
        }
    }
}

/// Takes the moment of a clock and drops everything finer than a millisecond.
impl From<Timestamp> for Instant {
    fn from(at: Timestamp) -> Self {
        Self(Timestamp::from_millisecond(at.as_millisecond()).unwrap_or(at))
    }
}

/// Gives the moment to a calculation with time zones.
impl From<Instant> for Timestamp {
    fn from(at: Instant) -> Self {
        at.0
    }
}

impl fmt::Display for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3}", self.0)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-050.
    #[test]
    fn one_form_of_text_is_read_and_written() {
        let text = "2026-12-22T09:15:04.120Z";
        let at = Instant::parse(text).unwrap();
        assert_eq!(at.unix_millis(), 1_797_930_904_120);
        assert_eq!(Instant::from_unix_millis(1_797_930_904_120), Ok(at));
        assert_eq!(at.to_string(), text);
        for other in [
            "",
            "2026-12-22T09:15:04Z",
            "2026-12-22T09:15:04.120+00:00",
            "2026-12-22T09:15:04.120Z ",
            "2026-12-22T09:15:04.120Z[UTC]",
            "2026-12-22T09:15:04.12aZ",
            "2026-12-31T23:59:60.000Z",
            "2026-02-29T00:00:00.000Z",
        ] {
            assert_eq!(Instant::parse(other), Err(NotAnInstant), "{other}");
        }
        assert_eq!(Instant::from_unix_millis(i64::MAX), Err(NotAnInstant));
    }

    // Verifies: ARC-050.
    #[test]
    fn everything_finer_than_a_millisecond_is_dropped() {
        let fine = Timestamp::from_nanosecond(1_999_999).unwrap();
        assert_eq!(Instant::from(fine).unix_millis(), 1);
        assert_eq!(
            Timestamp::from(Instant::from(fine)).as_nanosecond(),
            1_000_000
        );
    }
}
