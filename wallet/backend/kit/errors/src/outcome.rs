// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The three results of a call to another system.

use core::error::Error;
use core::fmt::{self, Write as _};

use kit_ids::MovementId;

use crate::{Code, Failure, UnknownCode};

/// The record of a step outside that belongs to no movement, for example a change of a card: the
/// ID of an entity of any kind but a movement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RecordId {
    prefix: [u8; 3],
    // Every entity ID has the same body, so that of a movement holds and checks it.
    body: MovementId,
}

impl RecordId {
    /// Reads an ID of the form `abc_` and a lower-case `UUIDv7`. Nothing comes back for another
    /// form and for the ID of a movement, which is named as a movement.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (prefix, body) = text.split_once('_')?;
        let prefix: [u8; 3] = prefix.as_bytes().try_into().ok()?;
        let formed = prefix.iter().all(u8::is_ascii_lowercase);
        if !formed || prefix.as_slice() == MovementId::PREFIX.as_bytes() {
            return None;
        }
        let body = MovementId::parse(&format!("{}_{body}", MovementId::PREFIX)).ok()?;
        Some(Self { prefix, body })
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.prefix
            .iter()
            .try_for_each(|letter| f.write_char(char::from(*letter)))?;
        f.write_str(self.body.to_string().trim_start_matches(MovementId::PREFIX))
    }
}

impl fmt::Debug for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// What a caller has to read to learn what happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToRead {
    /// The state of this movement.
    Movement(MovementId),
    /// The record of a step that belongs to no movement.
    Record(RecordId),
}

impl From<MovementId> for ToRead {
    fn from(movement: MovementId) -> Self {
        Self::Movement(movement)
    }
}

impl From<RecordId> for ToRead {
    fn from(record: RecordId) -> Self {
        Self::Record(record)
    }
}

impl fmt::Display for ToRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Movement(movement) => fmt::Display::fmt(movement, f),
            Self::Record(record) => fmt::Display::fmt(record, f),
        }
    }
}

/// An effect outside may have happened, money may have moved, and it is not known whether it
/// did. The caller gets the movement, or the record of a step that belongs to none, and has to
/// read its state. It is no `Error` and turns into no [`Failure`], so that it cannot
/// leave a program as a refusal; [`crate::Outward::unresolved`] is its only way out.
pub struct Unresolved {
    code: UnknownCode,
    to_read: ToRead,
    cause: Option<Box<dyn Error + Send + Sync + 'static>>,
}

impl Unresolved {
    /// The unknown outcome of this movement or record.
    #[must_use]
    pub fn new(code: UnknownCode, to_read: impl Into<ToRead>) -> Self {
        Self {
            code,
            to_read: to_read.into(),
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

    /// The movement or record that must be read.
    #[must_use]
    pub fn to_read(&self) -> ToRead {
        self.to_read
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
            .field("to_read", &format_args!("{}", self.to_read))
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
