// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is fixed about a kind of job.

use std::time::Duration;

use kit_db::Pace;

/// The name of a kind of job, how often it is tried, and how long one attempt may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    name: &'static str,
    attempts: u32,
    pace: Pace,
    time: Duration,
}

impl Plan {
    /// A job with this name, for example `cards.OrderCard`: 12 attempts, between them 1 s, 2 s,
    /// 4 s and so on up to 1 h, and 1 min for each.
    ///
    /// # Panics
    /// For a name of another form; in a constant, while the program is built.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        assert!(is_name(name), "a job is named module.Name");
        Self {
            name,
            attempts: 12,
            pace: Pace::new(Duration::from_secs(1), Duration::from_hours(1)),
            time: Duration::from_mins(1),
        }
    }

    /// The same with another number of attempts, at least one.
    #[must_use]
    pub const fn with_attempts(self, attempts: u32) -> Self {
        Self {
            attempts: if attempts == 0 { 1 } else { attempts },
            ..self
        }
    }

    /// The same with other intervals between the attempts.
    #[must_use]
    pub const fn with_pace(self, pace: Pace) -> Self {
        Self { pace, ..self }
    }

    /// The same with another time for one attempt. If its program ends, the job rests for this
    /// time before somebody else takes it.
    #[must_use]
    pub const fn with_time(self, time: Duration) -> Self {
        Self { time, ..self }
    }

    /// The name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) const fn attempts(&self) -> u32 {
        self.attempts
    }

    pub(crate) const fn time(&self) -> Duration {
        self.time
    }

    /// How long the taker keeps the job: longer than an attempt may take, so that two holders
    /// work at the same time only if the clocks of their machines differ widely.
    pub(crate) const fn hold(&self) -> Duration {
        self.time.saturating_add(Duration::from_secs(10))
    }

    /// When to try again after this attempt; `None` after the last one.
    pub(crate) fn rest_after(&self, attempt: u32) -> Option<Duration> {
        (attempt < self.attempts).then(|| self.pace.after(attempt))
    }
}

/// The form in which the database knows operations and jobs.
const fn is_name(name: &str) -> bool {
    let mut rest = name.as_bytes();
    let (mut before, mut after) = (0_u8, None::<u8>);
    while let Some((sign, tail)) = rest.split_first() {
        match (after, *sign) {
            (None, b'a'..=b'z') => before = before.saturating_add(1),
            (None, b'_' | b'-') if before > 0 => before = before.saturating_add(1),
            (None, b'.') if before > 0 => after = Some(0),
            (Some(0), b'a'..=b'z' | b'A'..=b'Z') => after = Some(1),
            (Some(count), b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') if count > 0 => {
                after = Some(count.saturating_add(1));
            }
            _ => return false,
        }
        rest = tail;
    }
    match after {
        Some(count) => before <= 40 && count > 0 && count <= 60,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-022.
    #[test]
    fn a_name_has_the_form_that_the_database_accepts() {
        for name in ["cards.OrderCard", "a.b", "pricing_limits.Reset_2"] {
            assert!(is_name(name), "{name}");
        }
        let long = format!("a.{}", "b".repeat(61));
        for name in [
            "",
            "cards",
            "cards.",
            ".Order",
            "Cards.Order",
            "cards.Order.Card",
            "a.1b",
        ]
        .into_iter()
        .chain([long.as_str()])
        {
            assert!(!is_name(name), "{name}");
        }
    }

    // Verifies: ARC-022.
    #[test]
    fn the_attempts_are_bounded_and_their_delays_grow() {
        let plan = Plan::new("sample.Work").with_attempts(4);
        let rests: Vec<Option<u64>> = (1..=5)
            .map(|attempt| plan.rest_after(attempt).map(|rest| rest.as_secs()))
            .collect();
        assert_eq!(rests, [Some(1), Some(2), Some(4), None, None]);
        assert_eq!(plan.with_attempts(0).rest_after(1), None);
    }
}
