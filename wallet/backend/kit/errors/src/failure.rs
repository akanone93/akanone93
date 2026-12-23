// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A failure of an operation and the mapping of a module's errors to codes.

use core::error::Error;
use core::fmt;
use core::time::Duration;

use crate::{Code, codes::general::General};

/// The advice on repeating a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Retry {
    /// Do not repeat. The advice wherever nothing else is stated.
    #[default]
    No,
    /// The same request may be repeated after this time.
    After(Duration),
    /// A repeat needs a new idempotency key.
    NewIntention,
}

/// A currency written as three capital letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Currency([u8; 3]);

impl Currency {
    /// Takes three capital letters and refuses everything else.
    #[must_use]
    pub fn new(letters: [u8; 3]) -> Option<Self> {
        letters
            .iter()
            .all(u8::is_ascii_uppercase)
            .then_some(Self(letters))
    }

    /// The three letters.
    #[must_use]
    pub fn letters(self) -> [u8; 3] {
        self.0
    }
}

/// A value for the text of an error. It cannot carry free text, so no name, number or address
/// of a person fits into it through a text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// A count, such as the attempts left.
    Count(i64),
    /// An amount in minor units, such as the remaining limit.
    Money {
        /// The amount in minor units.
        minor: i64,
        /// The currency of the amount.
        currency: Currency,
    },
    /// A point in time in seconds since 1970-01-01 UTC.
    Time(i64),
    /// A word fixed in the program, such as the name of a field.
    Term(&'static str),
}

/// The errors of one module. Each variant has exactly one code: [`ModuleError::code`] is a
/// `match` without a catch-all arm.
pub trait ModuleError: Error + Send + Sync + Sized + 'static {
    /// The generated codes of the module, so that no code of another module fits.
    type Code: Into<Code>;

    /// The code of this variant.
    fn code(&self) -> Self::Code;

    /// The advice on repeating; `no` unless the module states otherwise.
    fn retry(&self) -> Retry {
        Retry::No
    }

    /// Named values for the text. Never personal data.
    fn values(&self) -> Vec<(&'static str, Value)> {
        Vec::new()
    }

    /// An optional route or action that helps.
    fn next_step(&self) -> Option<&'static str> {
        None
    }
}

/// One failure of an operation. The caller gets code, reason, values and advice; the cause is
/// for the log only and appears in no other output of this type.
pub struct Failure {
    code: Code,
    retry: Retry,
    values: Vec<(&'static str, Value)>,
    next_step: Option<&'static str>,
    cause: Option<Box<dyn Error + Send + Sync + 'static>>,
}

impl Failure {
    /// A failure with a registered code, without values and with the advice `no`.
    #[must_use]
    pub fn new(code: impl Into<Code>) -> Self {
        Self {
            code: code.into(),
            retry: Retry::No,
            values: Vec::new(),
            next_step: None,
            cause: None,
        }
    }

    /// An unexpected fault, `WLT-0001`. The cause stays inside.
    #[must_use]
    pub fn internal(cause: impl Error + Send + Sync + 'static) -> Self {
        let mut failure = Self::new(General::INTERNAL);
        failure.cause = Some(Box::new(cause));
        failure
    }

    /// Replaces the advice on repeating.
    #[must_use]
    pub fn with_retry(mut self, retry: Retry) -> Self {
        self.retry = retry;
        self
    }

    /// Adds a named value; a value of the same name is replaced.
    #[must_use]
    pub fn with_value(mut self, name: &'static str, value: Value) -> Self {
        self.values.retain(|(other, _)| *other != name);
        self.values.push((name, value));
        self
    }

    /// Sets the route or action that helps.
    #[must_use]
    pub fn with_next_step(mut self, next_step: &'static str) -> Self {
        self.next_step = Some(next_step);
        self
    }

    /// The registered code.
    #[must_use]
    pub fn code(&self) -> Code {
        self.code
    }

    /// The stable name of the cause.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        self.code.reason()
    }

    /// The advice on repeating.
    #[must_use]
    pub fn retry(&self) -> Retry {
        self.retry
    }

    /// The named values for the text.
    #[must_use]
    pub fn values(&self) -> &[(&'static str, Value)] {
        &self.values
    }

    /// The route or action that helps, if there is one.
    #[must_use]
    pub fn next_step(&self) -> Option<&'static str> {
        self.next_step
    }

    /// The cause, for the log only. It must never be sent to a caller.
    #[must_use]
    pub fn log_cause(&self) -> Option<&(dyn Error + Send + Sync + 'static)> {
        self.cause.as_deref()
    }
}

impl<E: ModuleError> From<E> for Failure {
    fn from(error: E) -> Self {
        Self {
            code: error.code().into(),
            retry: error.retry(),
            values: error.values(),
            next_step: error.next_step(),
            cause: Some(Box::new(error)),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.code, self.reason())
    }
}

impl fmt::Debug for Failure {
    /// Leaves out cause and values.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Failure")
            .field("code", &format_args!("{}", self.code))
            .field("reason", &self.reason())
            .field("retry", &self.retry)
            .finish_non_exhaustive()
    }
}

impl Error for Failure {}
