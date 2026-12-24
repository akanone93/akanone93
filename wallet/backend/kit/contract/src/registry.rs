// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts of `kit-errors` that the macros name.

pub use kit_errors::{Class, Code, ModuleError, Registered, Retry, Statement};

/// The registered code of an error.
#[must_use]
pub fn code<E: ModuleError>(error: &E) -> Code {
    let registered: Registered = error.statement().code.into();
    registered.code()
}

/// Whether a code has this name in the generated enumeration: a constant for a code without
/// values, a function in lower case for one with values.
#[must_use]
pub fn is_named(code: Code, name: &str) -> bool {
    code.reason().eq_ignore_ascii_case(name)
}

/// The one step that a statement names, or none.
#[must_use]
pub fn step(steps: &[&'static str]) -> Option<&'static str> {
    steps.first().copied()
}
