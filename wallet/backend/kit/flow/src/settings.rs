// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of the flows.

use std::ops::RangeInclusive;
use std::time::Duration;

use kit_db::Pace;

const CHECK_AFTER: RangeInclusive<Duration> = Duration::from_secs(5)..=Duration::from_mins(5);
const CHECK_MAX: RangeInclusive<Duration> = Duration::from_mins(1)..=Duration::from_hours(1);
const STAFF_AFTER: RangeInclusive<Duration> = Duration::from_mins(10)..=Duration::from_hours(24);

/// `flow.checkAfter`, `flow.checkMax` and `flow.staffAfter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    check_after: Duration,
    check_max: Duration,
    staff_after: Duration,
}

impl Settings {
    /// Nothing for a value outside its bounds: the first question after 5 s to 5 min, the
    /// longest interval of 1 min to 1 h and not shorter than the first, and staff after 10 min
    /// to 24 h.
    #[must_use]
    pub fn new(check_after: Duration, check_max: Duration, staff_after: Duration) -> Option<Self> {
        let within = CHECK_AFTER.contains(&check_after)
            && CHECK_MAX.contains(&check_max)
            && STAFF_AFTER.contains(&staff_after);
        (within && check_after <= check_max).then_some(Self {
            check_after,
            check_max,
            staff_after,
        })
    }

    /// `flow.checkAfter`.
    #[must_use]
    pub const fn check_after(self) -> Duration {
        self.check_after
    }

    /// `flow.staffAfter`.
    #[must_use]
    pub const fn staff_after(self) -> Duration {
        self.staff_after
    }

    pub(crate) const fn pace(self) -> Pace {
        Pace::new(self.check_after, self.check_max)
    }
}

impl Default for Settings {
    /// 30 s, 15 min and 1 h.
    fn default() -> Self {
        Self {
            check_after: Duration::from_secs(30),
            check_max: Duration::from_mins(15),
            staff_after: Duration::from_hours(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-099.
    #[test]
    fn a_setting_outside_its_bounds_is_refused() {
        let new = |after: u64, max: u64, staff: u64| {
            let seconds = Duration::from_secs;
            Settings::new(seconds(after), seconds(max), seconds(staff))
        };
        assert_eq!(new(30, 900, 3600), Some(Settings::default()));
        assert!(new(5, 60, 600).is_some() && new(300, 3600, 86_400).is_some());
        for (after, max, staff) in [
            (4, 900, 3600),
            (301, 900, 3600),
            (30, 59, 3600),
            (30, 3601, 3600),
            (30, 900, 599),
            (30, 900, 86_401),
            (300, 60, 3600),
        ] {
            assert_eq!(new(after, max, staff), None, "{after} {max} {staff}");
        }
    }
}
