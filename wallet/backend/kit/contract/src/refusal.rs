// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How an operation refuses.

use core::fmt;

use kit_errors::{Code, Failure, GeneralError, ModuleError, Registered, Statement, codes};

use crate::{Misfit, Object, Wire};

/// The errors of a module, as [`module_errors!`](crate::module_errors) declares them.
pub trait ContractError: ModuleError {
    /// The code of every variant.
    fn codes() -> Vec<Code>;

    /// Every code of the document of the module. The suite compares it with
    /// [`codes`](Self::codes).
    fn documented() -> &'static [Code];

    /// Builds the variant of a code from its values; nothing for a code of another module.
    ///
    /// # Errors
    /// The value that is missing, unknown or malformed.
    fn build(code: Code, values: Object) -> Result<Option<Self>, Misfit>;

    /// Builds the refusal of a module below that this one passes on; nothing for the code of a
    /// module that is not named as one below.
    ///
    /// # Errors
    /// The value that is missing, unknown or malformed.
    fn below(code: Code, values: Object) -> Result<Option<Refused>, Misfit>;

    /// The values of the variant.
    fn details(&self) -> Object;
}

/// No error: for an interface that many modules implement. Each passes its own errors on with
/// [`Refusal::pass`], so that the caller has one form for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoError {}

impl fmt::Display for NoError {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl core::error::Error for NoError {}

impl ModuleError for NoError {
    type Code = Registered;

    fn statement(&self) -> Statement<Registered> {
        match *self {}
    }
}

impl ContractError for NoError {
    fn codes() -> Vec<Code> {
        Vec::new()
    }

    fn documented() -> &'static [Code] {
        &[]
    }

    fn build(_: Code, _: Object) -> Result<Option<Self>, Misfit> {
        Ok(None)
    }

    fn below(_: Code, _: Object) -> Result<Option<Refused>, Misfit> {
        Ok(None)
    }

    fn details(&self) -> Object {
        match *self {}
    }
}

/// Why an operation was not carried out, for certain. An unknown result has no place here.
#[derive(Debug)]
pub enum Refusal<E> {
    /// An error of the module itself.
    Module(E),
    /// A general error, or one of a module below, passed on with its code and its values.
    Passed(Refused),
}

impl<E: ContractError> Refusal<E> {
    /// The refusal as the module above passes it on: `below.await.map_err(Refusal::pass)?`.
    #[must_use]
    pub fn pass(self) -> Refused {
        self.into()
    }
}

impl<E: ContractError> From<E> for Refusal<E> {
    fn from(error: E) -> Self {
        Self::Module(error)
    }
}

impl<E> From<GeneralError> for Refusal<E> {
    fn from(error: GeneralError) -> Self {
        Self::Passed(Failure::from(error).into())
    }
}

impl<E> From<Failure> for Refusal<E> {
    fn from(failure: Failure) -> Self {
        Self::Passed(failure.into())
    }
}

impl<E> From<Refused> for Refusal<E> {
    fn from(refused: Refused) -> Self {
        Self::Passed(refused)
    }
}

impl<E: ContractError> From<Refusal<E>> for Refused {
    fn from(refusal: Refusal<E>) -> Self {
        match refusal {
            Refusal::Module(error) => Self::of(error),
            Refusal::Passed(refused) => refused,
        }
    }
}

/// A refusal as it leaves a module, whatever module it comes from.
pub struct Refused {
    /// Code, advice and values for the text.
    pub failure: Failure,
    /// The values of the module's error in their JSON form.
    pub details: Object,
}

impl Refused {
    /// The error of a module. A code that only raises an alarm loses its values, because the
    /// caller must not learn which check has refused.
    #[must_use]
    pub fn of<E: ContractError>(error: E) -> Self {
        let details = error.details();
        let own = crate::registry::code(&error);
        let failure = Failure::from(error);
        let details = if own == failure.code() {
            details
        } else {
            Object::new()
        };
        Self { failure, details }
    }
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            details: Object::new(),
        }
    }
}

impl From<GeneralError> for Refused {
    fn from(error: GeneralError) -> Self {
        Failure::from(error).into()
    }
}

impl From<Misfit> for Refused {
    fn from(misfit: Misfit) -> Self {
        Failure::from(misfit).into()
    }
}

impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.failure.fmt(f)
    }
}

/// Adds one value of an error.
#[doc(hidden)]
pub fn detail<T: Wire>(object: &mut Object, name: &'static str, value: &T) {
    if let serde_json::Value::Object(one) = crate::Writer::default().put(name, value).close() {
        object.extend(one);
    }
}

/// The registered code of a text `WLT-NNNN`, of whatever module; nothing for every other text.
#[must_use]
pub fn registered(text: &str) -> Option<Code> {
    let number = text.strip_prefix("WLT-")?.parse().ok()?;
    codes::find(number).filter(|code| code.to_string() == text)
}

/// The general error of a code, with a wait of one second where the error states one; nothing
/// for a code of a module, and for the fault of a program.
#[cfg(any(feature = "suite", feature = "fake"))]
pub(crate) fn general(code: Code) -> Option<GeneralError> {
    use GeneralError as G;
    let after = core::time::Duration::from_secs(1);
    let all = [
        G::InvalidRequest { field: "request" },
        G::NotAuthenticated,
        G::NotFound,
        G::NotAllowed,
        G::ChangedMeanwhile,
        G::KeyReused,
        G::StillRunning { after },
        G::TooManyRequests { after },
        G::DependencyUnavailable { after },
        G::DeadlineExceeded,
        G::ApprovalRequired,
        G::FeatureDisabled,
        G::Maintenance { after },
        G::AssuranceTooLow,
        G::StaffApprovalPending,
        G::ReducedService,
        G::StoppedForSafety,
    ];
    all.into_iter()
        .find(|error| crate::registry::code(error) == code)
}

/// Whether a code belongs to the fault of a program.
#[cfg(any(feature = "suite", feature = "fake"))]
pub(crate) fn is_fault(code: Code) -> bool {
    code == codes::general::General::INTERNAL.code()
}

/// The code of an unknown result; nothing for the code of a refusal.
#[cfg(any(feature = "suite", feature = "fake"))]
pub(crate) fn unknown_code(text: &str) -> Option<kit_errors::UnknownCode> {
    let all = [
        kit_errors::UnknownCode::DEADLINE_EXCEEDED,
        codes::connectors::Connectors::OUTCOME_UNKNOWN,
    ];
    all.into_iter()
        .find(|known| known.code().to_string() == text)
}
