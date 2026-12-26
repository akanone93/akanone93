// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why something was not done, and how it leaves the module.

use std::time::Duration;

use kit_contract::{Halt, NoError, Refusal};
use kit_db::{Constraint, DbError};
use kit_errors::{GeneralError, RecordId, ToRead, UnknownCode, Unresolved};

use crate::{BusinessError, Denied, Unavailable};

/// Why the module did not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// The module refuses, with a code of its own.
    #[error("{0}")]
    Refused(#[from] BusinessError),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// Another module refused; its code is passed on.
    #[error("refused by another module")]
    Passed(Box<kit_contract::Refused>),
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// An object that does not exist or belongs to somebody else: the two look the same.
    pub(crate) const fn not_found() -> Self {
        Self::General(GeneralError::NotFound)
    }

    pub(crate) const fn not_allowed() -> Self {
        Self::General(GeneralError::NotAllowed)
    }

    pub(crate) const fn changed() -> Self {
        Self::General(GeneralError::ChangedMeanwhile)
    }

    pub(crate) const fn unavailable() -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        })
    }
}

impl From<Unavailable> for Fault {
    fn from(_: Unavailable) -> Self {
        Self::unavailable()
    }
}

impl From<Denied> for Fault {
    fn from(denied: Denied) -> Self {
        match denied {
            Denied::Refused(refused) => Self::Passed(refused),
            Denied::Unavailable => Self::unavailable(),
        }
    }
}

/// Puts the fault of one item aside, so that it holds up no other; the worker tells the first.
/// Where the database itself does not answer, nothing more is tried.
pub(crate) fn aside(first: &mut Option<Fault>, done: Result<(), Fault>) -> Result<(), Fault> {
    let Err(fault) = done else { return Ok(()) };
    if let Fault::Database(error) = &fault
        && !matches!(error, DbError::Refused { .. } | DbError::NotAllowed)
    {
        return Err(fault);
    }
    first.get_or_insert(fault);
    Ok(())
}

pub(crate) fn refusal(fault: Fault) -> Refusal<BusinessError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Passed(refused) => Refusal::Passed(*refused),
        // Two at the same time met a rule of the database; nothing of this one stands.
        Fault::Database(DbError::Refused {
            kind: Constraint::Unique,
            ..
        }) => GeneralError::ChangedMeanwhile.into(),
        Fault::Database(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
    }
}

/// The end of an operation that acts. A commit whose result nobody knows stays unknown and
/// names the record that tells it.
pub(crate) fn halt(fault: Fault, record: &str) -> Halt<BusinessError> {
    if let Fault::Database(DbError::OutcomeUnknown { .. }) = &fault
        && let Some(record) = RecordId::parse(record)
    {
        let read = ToRead::from(record);
        return Halt::Unknown(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, read));
    }
    refusal(fault).into()
}

/// The shared interface of closing has no codes of this module: what is still open is a state
/// that does not fit, and the list says what.
#[expect(
    clippy::needless_pass_by_value,
    reason = "as `refusal`, handed to `map_err`"
)]
pub(crate) fn closing_refusal(fault: Fault) -> Refusal<NoError> {
    match fault {
        Fault::Refused(_) => GeneralError::ChangedMeanwhile.into(),
        Fault::General(error) => error.into(),
        Fault::Database(_) | Fault::Passed(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
    }
}
