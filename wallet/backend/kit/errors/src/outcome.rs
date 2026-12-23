// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The three results of a call to another system.

use crate::{Failure, Retry};

/// A failure whose effect is not known. It never advises a repeat: the state must be read.
#[derive(Debug)]
pub struct Unresolved(Failure);

impl Unresolved {
    /// Wraps a failure and sets its advice to `no`.
    #[must_use]
    pub fn new(failure: Failure) -> Self {
        Self(failure.with_retry(Retry::No))
    }

    /// The failure to report.
    #[must_use]
    pub fn failure(&self) -> &Failure {
        &self.0
    }
}

/// The result of an outside call. A caller has to handle all three; unknown stays unknown.
#[derive(Debug)]
#[must_use = "an outcome may be unknown and has to be handled"]
pub enum Outcome<T> {
    /// The effect happened.
    Done(T),
    /// The effect did not happen.
    NotDone(Failure),
    /// It is not known whether the effect happened.
    Unknown(Unresolved),
}

impl<T> Outcome<T> {
    /// An unknown result because of this failure.
    pub fn unknown(failure: Failure) -> Self {
        Self::Unknown(Unresolved::new(failure))
    }

    /// Changes the value of a done call and keeps the two other results as they are.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Outcome<U> {
        match self {
            Self::Done(value) => Outcome::Done(change(value)),
            Self::NotDone(failure) => Outcome::NotDone(failure),
            Self::Unknown(unresolved) => Outcome::Unknown(unresolved),
        }
    }
}
