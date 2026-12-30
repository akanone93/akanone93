// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How an operation with steps outside its own database ends without an answer.

use kit_errors::{Failure, GeneralError, Outcome, Unresolved};

use crate::{ContractError, Misfit, Refusal, Refused};

/// Why an operation that acts has no answer: refused for certain, or unknown.
///
/// `?` carries every refusal into it, and an unknown result as [`Unknown`](Self::Unknown). The
/// way back does not exist: an operation that only reads or writes cannot call one that acts
/// and turn its unknown result into a refusal.
///
/// ```compile_fail
/// # use kit_contract::{ContractError, Refusal};
/// fn as_refusal<E: ContractError>(unknown: kit_errors::Unresolved) -> Refusal<E> {
///     unknown.into()
/// }
/// ```
///
/// ```compile_fail
/// # use kit_contract::{ContractError, Halted, Refusal};
/// fn passed_on<E: ContractError>(below: Result<(), Halted>) -> Result<(), Refusal<E>> {
///     Ok(below?)
/// }
/// ```
#[derive(Debug)]
pub enum Halt<E> {
    /// An error of the module itself.
    Module(E),
    /// A general error, or one of a module below, passed on with its code and its values.
    Passed(Refused),
    /// Nobody knows whether it was carried out. It stays unknown until it is found out.
    Unknown(Unresolved),
}

impl<E: ContractError> Halt<E> {
    /// The end as the module above passes it on: `below.await.map_err(Halt::pass)?`.
    #[must_use]
    pub fn pass(self) -> Halted {
        self.into()
    }
}

/// The end of an operation without an answer, whatever module it comes from.
#[derive(Debug)]
pub enum Halted {
    /// Not carried out, for certain.
    Refused(Refused),
    /// Nobody knows whether it was carried out.
    Unknown(Unresolved),
}

/// The three results of a call to another system, for `?` in an operation that acts.
///
/// # Errors
/// The refusal, or the unknown result.
pub fn settle<T>(outcome: Outcome<T>) -> Result<T, Halted> {
    match outcome {
        Outcome::Done(value) => Ok(value),
        Outcome::NotDone(failure) => Err(Halted::Refused(failure.into())),
        Outcome::Unknown(unresolved) => Err(Halted::Unknown(unresolved)),
    }
}

impl<E: ContractError> From<E> for Halt<E> {
    fn from(error: E) -> Self {
        Self::Module(error)
    }
}

impl<E> From<Refusal<E>> for Halt<E> {
    fn from(refusal: Refusal<E>) -> Self {
        match refusal {
            Refusal::Module(error) => Self::Module(error),
            Refusal::Passed(refused) => Self::Passed(refused),
        }
    }
}

impl<E> From<Halted> for Halt<E> {
    fn from(halted: Halted) -> Self {
        match halted {
            Halted::Refused(refused) => Self::Passed(refused),
            Halted::Unknown(unresolved) => Self::Unknown(unresolved),
        }
    }
}

impl<E> From<Unresolved> for Halt<E> {
    fn from(unresolved: Unresolved) -> Self {
        Self::Unknown(unresolved)
    }
}

impl<E: ContractError> From<Halt<E>> for Halted {
    fn from(halt: Halt<E>) -> Self {
        match halt {
            Halt::Module(error) => Self::Refused(Refused::of(error)),
            Halt::Passed(refused) => Self::Refused(refused),
            Halt::Unknown(unresolved) => Self::Unknown(unresolved),
        }
    }
}

impl<E: ContractError> From<Refusal<E>> for Halted {
    fn from(refusal: Refusal<E>) -> Self {
        Self::Refused(refusal.into())
    }
}

impl From<Unresolved> for Halted {
    fn from(unresolved: Unresolved) -> Self {
        Self::Unknown(unresolved)
    }
}

macro_rules! refusals {
    ($($kind:ty)+) => {$(
        impl<E> From<$kind> for Halt<E> {
            fn from(refused: $kind) -> Self {
                Self::Passed(refused.into())
            }
        }

        impl From<$kind> for Halted {
            fn from(refused: $kind) -> Self {
                Self::Refused(refused.into())
            }
        }
    )+};
}

refusals! { Refused Failure GeneralError Misfit }
