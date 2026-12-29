// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why work inside the module stops.

use kit_contract::{Halt, Halted, Refusal, Refused};
use kit_db::DbError;
use kit_errors::{GeneralError, Unresolved};

use crate::TransferError;
use crate::ports::Down;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Fault {
    #[error("{0}")]
    Own(#[from] TransferError),
    #[error("{0}")]
    General(GeneralError),
    #[error("another part refused")]
    Passed(Refused),
    #[error("the result of another part is not known")]
    Unknown(Unresolved),
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// A value of the database or of another part does not have its form.
    #[error("the value {0} does not have its form")]
    Damaged(&'static str),
}

/// A part that is needed gave no usable answer.
const fn down() -> GeneralError {
    GeneralError::DependencyUnavailable {
        after: core::time::Duration::from_secs(5),
    }
}

pub(crate) const fn not_found() -> Fault {
    Fault::General(GeneralError::NotFound)
}

pub(crate) const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

pub(crate) const fn unbuilt() -> Fault {
    Fault::General(GeneralError::FeatureDisabled)
}

impl From<Down> for Fault {
    fn from(_: Down) -> Self {
        Self::General(down())
    }
}

impl From<Halted> for Fault {
    fn from(halted: Halted) -> Self {
        match halted {
            Halted::Refused(refused) => Self::Passed(refused),
            Halted::Unknown(unresolved) => Self::Unknown(unresolved),
        }
    }
}

impl From<Fault> for Refusal<TransferError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::Module(error),
            Fault::General(error) => Self::from(error),
            Fault::Passed(refused) => Self::Passed(refused),
            Fault::Unknown(_) | Fault::Database(_) | Fault::Damaged(_) => Self::from(down()),
        }
    }
}

impl From<Fault> for Halt<TransferError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Unknown(unresolved) => Self::Unknown(unresolved),
            other => Self::from(Refusal::from(other)),
        }
    }
}
