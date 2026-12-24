// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of states that wait for another part.

use std::collections::BTreeSet;
use std::time::Duration;

/// What ends a waiting state: the state that the record takes then.
///
/// For a movement each of its five final states is named; one that is left out does not build:
///
/// ```compile_fail
/// let ends = kit_flow::Ends::Movement {
///     completed: "active",
///     refused: "refused",
///     failed: "failed",
///     cancelled: "cancelled",
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    /// A movement.
    Movement {
        /// After `completed`.
        completed: &'static str,
        /// After `refused`.
        refused: &'static str,
        /// After `failed`.
        failed: &'static str,
        /// After `cancelled`.
        cancelled: &'static str,
        /// After `expired`.
        expired: &'static str,
    },
    /// The final answers of another part.
    Answers(&'static [&'static str]),
}

/// A state that waits for another part, what ends it, and when staff see it.
///
/// ```compile_fail
/// use std::time::Duration;
/// const WAITING: kit_flow::WaitingState = kit_flow::WaitingState::new(
///     "loan.paying", kit_flow::Ends::Answers(&[]), Duration::from_secs(3600));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingState {
    state: &'static str,
    ends: Ends,
    staff_after: Duration,
}

impl WaitingState {
    /// The declaration of the state.
    ///
    /// # Panics
    /// For an empty name, a part without an answer, or no time for staff; in a constant, while
    /// the program is built.
    #[must_use]
    pub const fn new(state: &'static str, ends: Ends, staff_after: Duration) -> Self {
        assert!(!state.is_empty(), "a waiting state has a name");
        assert!(!staff_after.is_zero(), "staff see it after some time");
        match ends {
            Ends::Movement {
                completed,
                refused,
                failed,
                cancelled,
                expired,
            } => assert!(
                !completed.is_empty()
                    && !refused.is_empty()
                    && !failed.is_empty()
                    && !cancelled.is_empty()
                    && !expired.is_empty(),
                "each final state of the movement ends it"
            ),
            Ends::Answers(answers) => assert!(!answers.is_empty(), "something ends it"),
        }
        Self {
            state,
            ends,
            staff_after,
        }
    }

    /// The name of the state.
    #[must_use]
    pub const fn state(&self) -> &'static str {
        self.state
    }

    /// What ends it.
    #[must_use]
    pub const fn ends(&self) -> Ends {
        self.ends
    }

    /// The time after which staff see it.
    #[must_use]
    pub const fn staff_after(&self) -> Duration {
        self.staff_after
    }
}

/// What is wrong in the register of a module; an empty list means nothing. A test of each
/// module expects that.
#[must_use]
pub fn check_register(states: &[WaitingState]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    states
        .iter()
        .filter(|waiting| !seen.insert(waiting.state))
        .map(|waiting| format!("{} stands twice", waiting.state))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-100.
    #[test]
    fn a_state_that_stands_twice_is_found() {
        const PAYING: WaitingState = WaitingState::new(
            "loan.paying",
            Ends::Answers(&["paid"]),
            Duration::from_hours(1),
        );
        assert_eq!(check_register(&[PAYING]), [""; 0]);
        assert_eq!(
            check_register(&[PAYING, PAYING]),
            ["loan.paying stands twice"]
        );
    }
}
