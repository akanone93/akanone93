// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one form in which an error leaves a program.

use core::time::Duration;

use crate::{Class, Code, Failure, Retry, ToRead, Unresolved, Value};

/// The advice in an answer: the field `retry` with the field that belongs to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    /// `no`: do not repeat.
    No,
    /// `after`: the same request may be repeated after so many whole seconds.
    After(u32),
    /// `new_intention`: a repeat needs a new idempotency key.
    NewIntention,
    /// `read_state`: money may have moved; read the state of this movement or record.
    ReadState(ToRead),
}

impl Advice {
    /// The value of the field `retry`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::After(_) => "after",
            Self::NewIntention => "new_intention",
            Self::ReadState(_) => "read_state",
        }
    }
}

impl From<Retry> for Advice {
    fn from(retry: Retry) -> Self {
        match retry {
            Retry::No => Self::No,
            Retry::After(time) => Self::After(whole_seconds(time)),
            Retry::NewIntention => Self::NewIntention,
        }
    }
}

/// Rounded up, so that nobody is asked back too early.
fn whole_seconds(time: Duration) -> u32 {
    let started = u64::from(time.subsec_nanos() > 0);
    u32::try_from(time.as_secs().saturating_add(started)).unwrap_or(u32::MAX)
}

/// The fields of the form of the errors contract, and the class for the transport. It is made
/// only from a [`Failure`] or an [`Unresolved`] and holds nothing of the cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outward {
    code: Code,
    class: Class,
    values: Vec<(&'static str, Value)>,
    advice: Advice,
    next_step: Option<&'static str>,
    trace_id: String,
}

impl Outward {
    /// The form of a refusal for the request with this trace identifier.
    #[must_use]
    pub fn refusal(failure: &Failure, trace_id: impl Into<String>) -> Self {
        Self {
            code: failure.code(),
            class: failure.class(),
            values: failure.values().to_vec(),
            advice: failure.retry().into(),
            next_step: failure.next_step(),
            trace_id: trace_id.into(),
        }
    }

    /// The form of an unknown outcome: always the class for "no answer in time", with the
    /// movement or record and the advice to read its state.
    #[must_use]
    pub fn unresolved(unresolved: &Unresolved, trace_id: impl Into<String>) -> Self {
        Self {
            code: unresolved.code(),
            class: Class::DeadlineExceeded,
            values: Vec::new(),
            advice: Advice::ReadState(unresolved.to_read()),
            next_step: None,
            trace_id: trace_id.into(),
        }
    }

    /// The field `code`; its `Display` writes `WLT-NNNN`. The code also gives the fields
    /// `reason` and `message_key`.
    #[must_use]
    pub fn code(&self) -> Code {
        self.code
    }

    /// HTTP status and Connect code. They are no fields of the form.
    #[must_use]
    pub fn class(&self) -> Class {
        self.class
    }

    /// The field `message_args`.
    #[must_use]
    pub fn message_args(&self) -> &[(&'static str, Value)] {
        &self.values
    }

    /// The fields `retry`, `retry_after`, `movement_id` and `record_id`.
    #[must_use]
    pub fn advice(&self) -> Advice {
        self.advice
    }

    /// The field `next_step`.
    #[must_use]
    pub fn next_step(&self) -> Option<&'static str> {
        self.next_step
    }

    /// The field `trace_id`, given by the request layer.
    #[must_use]
    pub fn trace_id(&self) -> &str {
        &self.trace_id
    }
}
