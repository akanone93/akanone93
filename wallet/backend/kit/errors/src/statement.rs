// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module states for each of its errors.

use core::error::Error;
use core::time::Duration;

use crate::{Class, Registered};

/// The advice of a refusal on repeating the request. An unknown outcome has its own advice, see
/// [`crate::Unresolved`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Do not repeat.
    No,
    /// The same request may be repeated after this time.
    After(Duration),
    /// A repeat needs a new idempotency key.
    NewIntention,
}

/// Everything a module states for one error. There is no default: a statement that leaves out a
/// field does not compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statement<C> {
    /// The code, with its values where the register lists some.
    pub code: C,
    /// The class of the error.
    pub class: Class,
    /// The advice on repeating.
    pub retry: Retry,
    /// The route or action that helps, or that there is none.
    pub next_step: Option<&'static str>,
}

/// The errors of one module. [`ModuleError::statement`] is a `match` without a catch-all arm, so
/// that a new variant without a statement does not compile.
pub trait ModuleError: Error + Send + Sync + Sized + 'static {
    /// The generated codes of the module, so that no code of another module fits.
    type Code: Into<Registered>;

    /// Code, class, advice and next step of this variant.
    fn statement(&self) -> Statement<Self::Code>;
}
