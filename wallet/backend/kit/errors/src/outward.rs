// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one form in which a failure leaves a program.

use crate::{Failure, Retry, Value};

/// The fields of the form of the errors contract. It holds nothing of the cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outward {
    /// Stable code `WLT-NNNN`.
    pub code: String,
    /// Stable name in capitals.
    pub reason: &'static str,
    /// Key of the text for the person.
    pub message_key: String,
    /// Values for the text.
    pub message_args: Vec<(&'static str, Value)>,
    /// The advice on repeating, with the time for `after`.
    pub retry: Retry,
    /// Optional route or action that helps.
    pub next_step: Option<&'static str>,
    /// Identifier for support, given by the request layer.
    pub trace_id: String,
}

impl Outward {
    /// The outward form of a failure for the request with this trace identifier.
    #[must_use]
    pub fn new(failure: &Failure, trace_id: impl Into<String>) -> Self {
        let code = failure.code();
        Self {
            code: code.to_string(),
            reason: code.reason(),
            message_key: code.message_key(),
            message_args: failure.values().to_vec(),
            retry: failure.retry(),
            next_step: failure.next_step(),
            trace_id: trace_id.into(),
        }
    }
}
