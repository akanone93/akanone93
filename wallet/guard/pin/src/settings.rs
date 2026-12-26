// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings that act in this service, with the bounds that are part of the program. A value
//! outside of them does not exist here, whoever has signed it.

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// The most PINs of an institution's own list of weak ones.
const MOST_WEAK: usize = 1000;

/// The values in force. A new value replaces the delivered one only through [`Settings::set`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Settings {
    challenge_lifetime: u64,
    length: usize,
    max_attempts: u32,
    waits: Vec<(u32, u64)>,
    history: u32,
    weak: Vec<String>,
    recovery_wait: u64,
    recovery_lifetime: u64,
    cooling_off: u64,
}

impl Default for Settings {
    /// The delivered values.
    fn default() -> Self {
        Self {
            challenge_lifetime: 2 * MINUTE,
            length: 6,
            max_attempts: 5,
            waits: vec![(3, MINUTE), (4, 15 * MINUTE)],
            history: 5,
            weak: Vec::new(),
            recovery_wait: DAY,
            recovery_lifetime: 14 * DAY,
            cooling_off: DAY,
        }
    }
}

/// A setting that this service does not have, or a value outside of its bounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OutOfBounds;

impl Settings {
    /// Takes one value. Times are whole seconds; a waiting time is `<attempt>;<seconds>`.
    ///
    /// # Errors
    /// [`OutOfBounds`]; then nothing has changed.
    pub(crate) fn set(&mut self, name: &str, value: &[String]) -> Result<(), OutOfBounds> {
        let mut next = self.clone();
        match name {
            "identity.challengeLifetime" => next.challenge_lifetime = millis(value)?,
            "identity.pinLength" => next.length = number(value)?,
            "identity.pinMaxAttempts" => next.max_attempts = number(value)?,
            "identity.pinWaits" => next.waits = waits(value)?,
            "identity.pinHistory" => next.history = number(value)?,
            "identity.pinWeakList" => next.weak = value.to_vec(),
            "identity.recoveryWait" => next.recovery_wait = millis(value)?,
            "identity.recoveryLifetime" => next.recovery_lifetime = millis(value)?,
            "identity.coolingOff" => next.cooling_off = millis(value)?,
            _ => return Err(OutOfBounds),
        }
        if !next.is_within_bounds() {
            return Err(OutOfBounds);
        }
        *self = next;
        Ok(())
    }

    fn is_within_bounds(&self) -> bool {
        let rising = |pair: &[(u32, u64)]| match pair {
            [(one, shorter), (other, longer)] => one < other && shorter <= longer,
            _ => true,
        };
        let digits = |pin: &String| {
            (4..=8).contains(&pin.len()) && pin.bytes().all(|digit| digit.is_ascii_digit())
        };
        (30 * SECOND..=5 * MINUTE).contains(&self.challenge_lifetime)
            && (4..=8).contains(&self.length)
            && (3..=5).contains(&self.max_attempts)
            && self.waits.windows(2).all(rising)
            && self
                .waits
                .iter()
                .all(|(attempt, wait)| (1..=5).contains(attempt) && (MINUTE..=DAY).contains(wait))
            && (3..=12).contains(&self.history)
            && self.weak.len() <= MOST_WEAK
            && self.weak.iter().all(digits)
            && (12 * HOUR..=14 * DAY).contains(&self.recovery_wait)
            && (3 * DAY..=30 * DAY).contains(&self.recovery_lifetime)
            && self.recovery_wait.saturating_mul(2) <= self.recovery_lifetime
            && (1..=14 * DAY).contains(&self.cooling_off)
    }

    /// Life of a one-time number in milliseconds.
    pub(crate) const fn challenge_lifetime(&self) -> u64 {
        self.challenge_lifetime
    }

    /// Digits of a new PIN.
    pub(crate) const fn length(&self) -> usize {
        self.length
    }

    /// The wrong PIN that locks.
    pub(crate) const fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    /// The waiting time in milliseconds after the wrong PIN with this number, if there is one.
    pub(crate) fn wait_after(&self, attempt: u32) -> Option<u64> {
        let mut waits = self.waits.iter();
        waits
            .find(|(number, _)| *number == attempt)
            .map(|(_, wait)| *wait)
    }

    /// How many of the last PINs are refused as a new one.
    pub(crate) const fn history(&self) -> u32 {
        self.history
    }

    /// The institution's own weak PINs, in addition to those of the release.
    pub(crate) fn weak(&self) -> &[String] {
        &self.weak
    }

    /// Waiting time of a recovery in milliseconds.
    pub(crate) const fn recovery_wait(&self) -> u64 {
        self.recovery_wait
    }

    /// Life of a recovery in milliseconds.
    pub(crate) const fn recovery_lifetime(&self) -> u64 {
        self.recovery_lifetime
    }

    /// For how long a further phone cannot speak for another one, in milliseconds.
    pub(crate) const fn cooling_off(&self) -> u64 {
        self.cooling_off
    }
}

fn number<T: std::str::FromStr>(value: &[String]) -> Result<T, OutOfBounds> {
    match value {
        [only] => digits(only),
        _ => Err(OutOfBounds),
    }
}

/// A number in its one written form.
fn digits<T: std::str::FromStr>(text: &str) -> Result<T, OutOfBounds> {
    let plain =
        text.bytes().all(|digit| digit.is_ascii_digit()) && (text == "0" || !text.starts_with('0'));
    text.parse().ok().filter(|_| plain).ok_or(OutOfBounds)
}

fn millis(value: &[String]) -> Result<u64, OutOfBounds> {
    number::<u64>(value)?.checked_mul(SECOND).ok_or(OutOfBounds)
}

fn waits(value: &[String]) -> Result<Vec<(u32, u64)>, OutOfBounds> {
    let wait = |text: &String| {
        let (attempt, seconds) = text.split_once(';').ok_or(OutOfBounds)?;
        let seconds = digits::<u64>(seconds)?;
        let wait = seconds.checked_mul(SECOND).ok_or(OutOfBounds)?;
        Ok((digits(attempt)?, wait))
    };
    value.iter().map(wait).collect()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::type_complexity,
        reason = "the table of cases is written in place"
    )]

    use super::{OutOfBounds, Settings};

    fn set(name: &str, value: &[&str]) -> Result<Settings, OutOfBounds> {
        let value: Vec<String> = value.iter().map(ToString::to_string).collect();
        let mut settings = Settings::default();
        settings.set(name, &value).map(|()| settings)
    }

    // Verifies: IDN-016.
    #[test]
    fn a_value_on_the_bound_is_taken_and_one_outside_is_not() {
        let cases: &[(&str, &[&[&str]], &[&[&str]])] = &[
            (
                "identity.challengeLifetime",
                &[&["30"], &["300"]],
                &[&["29"], &["301"], &["2 min"], &["030"], &[], &["60", "60"]],
            ),
            ("identity.pinLength", &[&["4"], &["8"]], &[&["3"], &["9"]]),
            (
                "identity.pinMaxAttempts",
                &[&["3"], &["5"]],
                &[&["2"], &["6"], &["0"], &["-1"]],
            ),
            (
                "identity.pinWaits",
                &[&["3;60"], &["1;60", "2;60", "3;86400"]],
                &[
                    &["3;59"],
                    &["3;86401"],
                    &["3;120", "4;60"],
                    &["4;60", "3;60"],
                    &["0;60"],
                    &["6;60"],
                    &["3"],
                ],
            ),
            (
                "identity.pinHistory",
                &[&["3"], &["12"]],
                &[&["2"], &["13"]],
            ),
            (
                "identity.pinWeakList",
                &[&["738291", "0420"]],
                &[&["12"], &["abcdef"]],
            ),
            (
                "identity.recoveryWait",
                &[&["43200"], &["604800"]],
                &[&["43199"], &["604801"]],
            ),
            (
                "identity.recoveryLifetime",
                &[&["259200"], &["2592000"]],
                &[&["172800"], &["2592001"]],
            ),
            (
                "identity.coolingOff",
                &[&["1209600"]],
                &[&["0"], &["1209601"]],
            ),
            ("identity.pinPadOrder", &[], &[&["random"]]),
            ("identity.pinUnknown", &[], &[&["1"]]),
        ];
        for (name, right, wrong) in cases {
            for value in *right {
                assert!(set(name, value).is_ok(), "{name} {value:?}");
            }
            for value in *wrong {
                assert_eq!(set(name, value), Err(OutOfBounds), "{name} {value:?}");
            }
        }
    }

    // Verifies: IDN-016.
    #[test]
    fn a_refused_value_changes_nothing() {
        let mut settings = Settings::default();
        let refused = settings.set("identity.pinMaxAttempts", &["9".to_owned()]);
        assert_eq!(refused, Err(OutOfBounds));
        assert_eq!(settings, Settings::default());
    }
}
