// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Growing intervals and the reasons of attempts that did not succeed.

use std::time::Duration;

/// Growing intervals: each is twice the one before, up to a longest one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    first: Duration,
    longest: Duration,
}

impl Pace {
    /// Intervals from the first to the longest. A longest that is shorter than the first counts
    /// for all.
    #[must_use]
    pub const fn new(first: Duration, longest: Duration) -> Self {
        Self { first, longest }
    }

    /// The interval after this attempt, counted from 1.
    #[must_use]
    pub fn after(self, attempt: u32) -> Duration {
        let doublings = attempt.saturating_sub(1);
        2_u32
            .checked_pow(doublings)
            .and_then(|times| self.first.checked_mul(times))
            .map_or(self.longest, |time| time.min(self.longest))
    }
}

/// Why an attempt did not succeed: a code that is fixed in the program, so that no value of a
/// person can stand in a list of failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reason(&'static str);

impl Reason {
    /// A code of lower-case letters, digits and `_`, at most 64 characters long.
    ///
    /// # Panics
    /// For another form; in a constant, while the program is built.
    #[must_use]
    pub const fn new(code: &'static str) -> Self {
        let mut rest = code.as_bytes();
        assert!(!rest.is_empty() && rest.len() <= 64, "length of the reason");
        assert!(
            matches!(rest.first(), Some(b'a'..=b'z')),
            "a reason starts with a letter"
        );
        while let Some((sign, tail)) = rest.split_first() {
            assert!(
                matches!(*sign, b'a'..=b'z' | b'0'..=b'9' | b'_'),
                "a reason is a code"
            );
            rest = tail;
        }
        Self(code)
    }

    /// The code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

        // Verifies: ARC-022, ARC-099.
        #[test]
        fn intervals_grow_and_stay_within_their_bounds(
            first in 1_u64..100_000, more in 0_u64..10_000_000, attempt in 0_u32..200,
        ) {
            let longest = first.saturating_add(more);
            let pace = Pace::new(Duration::from_millis(first), Duration::from_millis(longest));
            let (now, next) = (pace.after(attempt), pace.after(attempt.saturating_add(1)));
            prop_assert!(now <= next);
            prop_assert!(now >= Duration::from_millis(first));
            prop_assert!(next <= Duration::from_millis(longest));
        }
    }

    // Verifies: ARC-022.
    #[test]
    fn each_interval_is_twice_the_one_before() {
        let pace = Pace::new(Duration::from_secs(1), Duration::from_secs(60));
        let seconds: Vec<u64> = (1..=8)
            .map(|attempt| pace.after(attempt).as_secs())
            .collect();
        assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60]);
    }
}
