// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The cases, a file for each group of §12.2 and one for those of the types.

pub(crate) mod a;
pub(crate) mod b;
pub(crate) mod c;
pub(crate) mod d;
pub(crate) mod e;
pub(crate) mod f;
pub(crate) mod g;
pub(crate) mod h;
pub(crate) mod i;
pub(crate) mod types;

use std::time::Instant;

use kit_connector::{Class, Detail, Outcome};
use serde_json::Value;

/// Measures how long a program really takes, which the clock of a case does not say.
pub(crate) struct Stopwatch(Instant);

impl Stopwatch {
    #[expect(
        clippy::disallowed_methods,
        reason = "a measurement, not a business instant"
    )]
    pub(crate) fn start() -> Self {
        Self(Instant::now())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a measurement, not a business instant"
    )]
    pub(crate) fn micros(&self) -> u128 {
        self.0.elapsed().as_micros()
    }
}

/// How a case ended when it did not fail.
pub(crate) enum Done {
    Passed,
    /// The manifest does not offer the feature; the field is named.
    NotApplicable(&'static str),
}

/// A case ends passed, not applicable, or failed with a reason.
pub(crate) type Run = Result<Done, &'static str>;

pub(crate) const PASS: Run = Ok(Done::Passed);

pub(crate) fn ensure(holds: bool, reason: &'static str) -> Result<(), &'static str> {
    if holds { Ok(()) } else { Err(reason) }
}

/// Whether an answer has this class and detail.
pub(crate) fn is(
    outcome: &Outcome<Value>,
    class: Class,
    detail: Option<Detail>,
    reason: &'static str,
) -> Result<(), &'static str> {
    ensure(outcome.class == class && outcome.detail == detail, reason)
}
