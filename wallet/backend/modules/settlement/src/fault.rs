// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why work inside the module stops.

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::SettlementError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Fault {
    #[error("{0}")]
    Own(#[from] SettlementError),
    #[error("{0}")]
    General(GeneralError),
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// A value of the database or of another part does not have its form.
    #[error("the value {0} does not have its form")]
    Damaged(&'static str),
    /// The test build ended the work here.
    #[cfg(feature = "crash")]
    #[error("stopped by the test")]
    Stopped,
}

/// A part that is needed gave no usable answer: nothing is changed.
pub(crate) const fn down() -> Fault {
    Fault::General(GeneralError::DependencyUnavailable {
        after: core::time::Duration::from_secs(5),
    })
}

pub(crate) const fn not_found() -> Fault {
    Fault::General(GeneralError::NotFound)
}

impl From<Fault> for Refusal<SettlementError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::Module(error),
            Fault::General(error) => Self::from(error),
            Fault::Database(_) | Fault::Damaged(_) => {
                Self::from(GeneralError::DependencyUnavailable {
                    after: core::time::Duration::from_secs(5),
                })
            }
            #[cfg(feature = "crash")]
            Fault::Stopped => Self::from(GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(5),
            }),
        }
    }
}

impl From<Fault> for Halt<SettlementError> {
    fn from(fault: Fault) -> Self {
        Self::from(Refusal::from(fault))
    }
}
