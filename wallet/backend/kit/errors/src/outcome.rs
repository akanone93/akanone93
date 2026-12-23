// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The three results of a call to another system.

use core::error::Error;
use core::fmt;

use kit_ids::MovementId;

use crate::{Code, Failure, UnknownCode};

/// Money may have moved, and it is not known whether it did. The caller gets the movement and
/// has to read its state. It is no `Error` and turns into no [`Failure`], so that it cannot
/// leave a program as a refusal; [`crate::Outward::unresolved`] is its only way out.
pub struct Unresolved {
    code: UnknownCode,
    movement: MovementId,
    cause: Option<Box<dyn Error + Send + Sync + 'static>>,
}

impl Unresolved {
    /// The unknown outcome of this movement.
    #[must_use]
    pub fn new(code: UnknownCode, movement: MovementId) -> Self {
        Self {
            code,
            movement,
            cause: None,
        }
    }

    /// Adds the cause for the log.
    #[must_use]
    pub fn with_cause(mut self, cause: impl Error + Send + Sync + 'static) -> Self {
        self.cause = Some(Box::new(cause));
        self
    }

    /// The registered code.
    #[must_use]
    pub fn code(&self) -> Code {
        self.code.code()
    }

    /// The movement whose state must be read.
    #[must_use]
    pub fn movement(&self) -> MovementId {
        self.movement
    }

    /// The cause, for the log only.
    #[must_use]
    pub fn log_cause(&self) -> Option<&(dyn Error + Send + Sync + 'static)> {
        self.cause.as_deref()
    }
}

impl fmt::Debug for Unresolved {
    /// Leaves out the cause.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Unresolved")
            .field("code", &format_args!("{}", self.code()))
            .field("movement", &format_args!("{}", self.movement))
            .finish_non_exhaustive()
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
    /// Changes the value of a done call and keeps the two other results as they are.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Outcome<U> {
        match self {
            Self::Done(value) => Outcome::Done(change(value)),
            Self::NotDone(failure) => Outcome::NotDone(failure),
            Self::Unknown(unresolved) => Outcome::Unknown(unresolved),
        }
    }
}
