// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of the events.

use std::time::Duration;

const DAY: Duration = Duration::from_hours(24);

/// `events.maxAttempts` and `events.retention`, within their bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    max_attempts: u32,
    retention: Duration,
}

impl Settings {
    /// Settings with 3 to 30 attempts and a retention of 7 to 400 days; `None` outside of these.
    #[must_use]
    pub fn new(max_attempts: u32, retention: Duration) -> Option<Self> {
        let days = DAY.saturating_mul(7)..=DAY.saturating_mul(400);
        let within = (3..=30).contains(&max_attempts) && days.contains(&retention);
        within.then_some(Self {
            max_attempts,
            retention,
        })
    }

    pub(crate) const fn max_attempts(self) -> u32 {
        self.max_attempts
    }

    pub(crate) const fn retention(self) -> Duration {
        self.retention
    }
}

impl Default for Settings {
    /// 12 attempts and 30 days.
    fn default() -> Self {
        Self {
            max_attempts: 12,
            retention: DAY.saturating_mul(30),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-074.
    #[test]
    fn settings_outside_their_bounds_are_refused() {
        assert!(Settings::new(12, DAY * 30).is_some_and(|given| given == Settings::default()));
        for (attempts, days) in [(2, 30), (31, 30), (12, 6), (12, 401), (0, 0)] {
            assert_eq!(Settings::new(attempts, DAY * days), None);
        }
    }
}
