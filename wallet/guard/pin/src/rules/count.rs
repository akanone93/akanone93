// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The counter of wrong PINs. An attempt is counted as wrong before the PIN is compared; a right
//! PIN begins the count again, and an attempt that could not be compared is taken back.

use proofs::Instant;

use crate::settings::Settings;

/// What the service stores. Waiting is the state `Active` with a time that has not passed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Active,
    Locked,
    Ended,
}

/// The counter of one person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Count {
    pub(crate) state: State,
    pub(crate) tries: u32,
    pub(crate) last_try_at: Option<Instant>,
    pub(crate) wait_until: Option<Instant>,
}

/// Why no PIN is compared now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Barred {
    /// Until then every PIN is refused.
    Waiting(Instant),
    Locked,
    Ended,
}

impl Count {
    /// The counter after a right PIN and for a new one.
    pub(crate) const START: Self = Self {
        state: State::Active,
        tries: 0,
        last_try_at: None,
        wait_until: None,
    };

    /// Whether a PIN is compared at this time.
    pub(crate) fn admits(&self, now: Instant) -> Result<(), Barred> {
        match (self.state, self.wait_until) {
            (State::Ended, _) => Err(Barred::Ended),
            (State::Locked, _) => Err(Barred::Locked),
            (State::Active, Some(until)) if now < until => Err(Barred::Waiting(until)),
            (State::Active, _) => Ok(()),
        }
    }

    /// The counter with one more attempt, as if it were wrong. Refused while no PIN is compared.
    pub(crate) fn attempt(&self, now: Instant, settings: &Settings) -> Result<Self, Barred> {
        self.admits(now)?;
        Ok(Self::after(self.tries.saturating_add(1), now, settings))
    }

    /// The counter without one attempt, whose number was `tries` when it was counted. A waiting
    /// time that this attempt has started ends with it.
    pub(crate) fn take_back(&self, tries: u32, settings: &Settings) -> Self {
        if self.state == State::Ended {
            return *self;
        }
        let left = self.tries.saturating_sub(1);
        match self.last_try_at {
            Some(last) if left > 0 && tries < self.tries => Self::after(left, last, settings),
            last => Self {
                state: State::Active,
                tries: left,
                last_try_at: last,
                wait_until: None,
            },
        }
    }

    fn after(tries: u32, at: Instant, settings: &Settings) -> Self {
        let locked = tries >= settings.max_attempts();
        Self {
            state: if locked { State::Locked } else { State::Active },
            tries,
            last_try_at: Some(at),
            wait_until: settings
                .wait_after(tries)
                .filter(|_| !locked)
                .and_then(|wait| at.as_millis().checked_add(wait))
                .and_then(|until| Instant::from_millis(until).ok()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        reason = "small fixed numbers, and an overflow stops the test"
    )]

    use super::{Barred, Count, State};
    use crate::settings::Settings;
    use proofs::Instant;
    use proptest::prelude::*;

    const MINUTE: u64 = 60_000;

    fn at(millis: u64) -> Instant {
        Instant::from_millis(1_800_000_000_000 + millis).unwrap()
    }

    // Verifies: IDN-007, IDN-008.
    #[test]
    fn the_third_waits_a_minute_the_fourth_a_quarter_of_an_hour_and_the_fifth_locks() {
        let settings = Settings::default();
        let one = Count::START.attempt(at(0), &settings).unwrap();
        let two = one.attempt(at(1), &settings).unwrap();
        assert_eq!((two.tries, two.wait_until), (2, None));
        let three = two.attempt(at(2), &settings).unwrap();
        assert_eq!(three.wait_until, Some(at(2 + MINUTE)));
        let early = three.attempt(at(1 + MINUTE), &settings);
        assert_eq!(early, Err(Barred::Waiting(at(2 + MINUTE))));
        let four = three.attempt(at(2 + MINUTE), &settings).unwrap();
        assert_eq!(four.wait_until, Some(at(2 + 16 * MINUTE)));
        let five = four.attempt(at(2 + 16 * MINUTE), &settings).unwrap();
        assert_eq!((five.state, five.wait_until), (State::Locked, None));
        assert_eq!(five.admits(at(1000 * MINUTE)), Err(Barred::Locked));
    }

    // Verifies: IDN-010.
    #[test]
    fn an_attempt_that_is_taken_back_leaves_no_trace() {
        let settings = Settings::default();
        let mut before = Count::START;
        for number in 1..=5 {
            let now = at(u64::from(number) * 20 * MINUTE);
            let counted = before.attempt(now, &settings).unwrap();
            let back = counted.take_back(number, &settings);
            assert_eq!((back.state, back.tries), (State::Active, number - 1));
            assert_eq!(back.admits(now), Ok(()));
            before = counted;
        }
    }

    // Verifies: IDN-010.
    #[test]
    fn when_two_of_three_at_once_are_taken_back_only_the_third_counts() {
        let settings = Settings::default();
        let mut count = Count::START;
        for _ in 0..3 {
            count = count.attempt(at(0), &settings).unwrap();
        }
        let count = count.take_back(1, &settings);
        assert_eq!((count.tries, count.wait_until), (2, None));
        let count = count.take_back(3, &settings);
        assert_eq!(count.tries, 1);
        assert_eq!(count.admits(at(0)), Ok(()));
    }

    proptest! {
        // Verifies: IDN-006, IDN-007, IDN-008.
        #[test]
        fn no_order_of_attempts_gives_more_than_the_limit(
            pauses in prop::collection::vec(0_u64..20 * MINUTE, 1..60),
        ) {
            let settings = Settings::default();
            let (mut count, mut now, mut compared) = (Count::START, 0, 0);
            for pause in pauses {
                now += pause;
                match count.attempt(at(now), &settings) {
                    Ok(next) => {
                        compared += 1;
                        prop_assert_eq!(next.tries, count.tries + 1);
                        count = next;
                    }
                    Err(Barred::Waiting(until)) => prop_assert!(at(now) < until),
                    Err(barred) => prop_assert_eq!(barred, Barred::Locked),
                }
            }
            prop_assert!(compared <= 5);
        }
    }
}
