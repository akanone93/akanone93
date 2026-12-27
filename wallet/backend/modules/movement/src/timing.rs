// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! When a movement is executed (MOV-006) and how long a submission is waited for
//! (MOV-018).

use std::time::Duration;

use kit_ids::{BusinessDate, Instant};
use kit_money::Currency;

use crate::MovementError;
use crate::engine::{Engine, Fault};

/// The answer of the calendar: cut-off times and holidays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionDay {
    /// It is executed today.
    Today,
    /// It cannot be executed today; it is executed on this date.
    On(BusinessDate),
}

/// The later date of execution, if it is not today, from the answer of the calendar.
fn day_of_execution(
    answer: Option<ExecutionDay>,
    now: Instant,
) -> Result<Option<BusinessDate>, MovementError> {
    match answer {
        Some(ExecutionDay::Today) => Ok(None),
        Some(ExecutionDay::On(date))
            if now.to_string().get(..10) <= Some(date.to_string().as_str()) =>
        {
            Ok(Some(date))
        }
        _ => Err(MovementError::NetworkUnavailable),
    }
}

impl Engine {
    /// The later date of execution, if it is not today. Without an answer, or with a date
    /// that has passed, the quote is refused: nothing is guessed.
    pub(crate) fn executes_on(
        &self,
        movement_type: &str,
        currency: Currency,
    ) -> Result<Option<BusinessDate>, Fault> {
        let now = self.parts.clock.now();
        let answer = self
            .parts
            .configuration
            .execution_day(movement_type, currency, now);
        day_of_execution(answer, now).map_err(Fault::from)
    }

    /// `movement.submitWait`, kept within its bounds of 1 to 20 seconds.
    pub(crate) fn submit_wait(&self) -> Duration {
        let set = self.parts.configuration.submit_wait_ms();
        Duration::from_millis(set.clamp(1_000, 20_000))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests may stop")]

    use super::{ExecutionDay, day_of_execution};
    use crate::MovementError;
    use kit_ids::{BusinessDate, Clock, FixedClock, Instant};

    fn at(text: &str) -> Instant {
        Instant::parse(text).unwrap()
    }

    // Verifies: MOV-006.
    #[test]
    fn a_later_day_is_named_and_an_unknown_or_past_one_refuses() {
        let now = at("2026-03-10T23:59:59.999Z");
        let on = |day| Some(ExecutionDay::On(BusinessDate::parse(day).unwrap()));
        let none = Err(MovementError::NetworkUnavailable);
        for (answer, wanted) in [
            (Some(ExecutionDay::Today), Ok(None)),
            (on("2026-03-11"), Ok(Some("2026-03-11".to_owned()))),
            (on("2027-01-01"), Ok(Some("2027-01-01".to_owned()))),
            (on("2026-03-09"), none.clone()),
            (on("2025-12-31"), none.clone()),
            (None, none),
        ] {
            let day = day_of_execution(answer, now);
            assert_eq!(day.map(|day| day.map(|day| day.to_string())), wanted);
        }
    }

    // Verifies: MOV-064. The engine reads the time only from the clock that it is given, so
    // that a year passes as fast as a test sets it.
    #[test]
    fn only_the_given_clock_tells_the_time() {
        let clock = FixedClock::new(at("2026-01-01T00:00:00.000Z"));
        let due = Some(ExecutionDay::On(BusinessDate::parse("2026-12-31").unwrap()));
        let mut open = 0;
        for day in 0..400_i64 {
            let ms = at("2026-01-01T00:00:00.000Z").unix_millis() + day * 86_400_000;
            clock.set(Instant::from_unix_millis(ms).unwrap());
            open += u32::from(day_of_execution(due, clock.now()).is_ok());
        }
        assert_eq!(open, 365);
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut read = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|kind| kind != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let product = text.split("#[cfg(test)]").next().unwrap();
            for word in ["SystemTime", "SystemClock", "Instant::now", "Utc::now"] {
                assert!(!product.contains(word), "{path:?} reads {word}");
            }
            read += 1;
        }
        assert!(read > 30, "{read}");
    }
}
