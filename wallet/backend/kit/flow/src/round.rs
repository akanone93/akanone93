// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

/// A round of background work whose steps do not need each other. Every step is done, whatever
/// became of the one before it, and the first fault is told at the end: one part that does not
/// answer holds back nothing else.
#[derive(Debug)]
#[must_use = "a fault of a step is told by `end`"]
pub struct Round<E>(Option<E>);

impl<E> Round<E> {
    /// A round in which nothing failed yet.
    pub const fn new() -> Self {
        Self(None)
    }

    /// Notes how a step ended.
    pub fn note<T>(&mut self, step: Result<T, E>) {
        if let Err(fault) = step {
            self.0.get_or_insert(fault);
        }
    }

    /// How the round ended.
    ///
    /// # Errors
    /// The first fault of its steps.
    pub fn end(self) -> Result<(), E> {
        self.0.map_or(Ok(()), Err)
    }
}

impl<E> Default for Round<E> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::Round;

    #[test]
    fn the_first_fault_is_told_and_no_step_is_left_out() {
        let mut round = Round::new();
        for step in [Ok(1), Err("first"), Ok(2), Err("second")] {
            round.note(step);
        }
        assert_eq!(round.end(), Err("first"));
        let mut round = Round::<&str>::default();
        round.note(Ok(()));
        assert_eq!(round.end(), Ok(()));
    }
}
