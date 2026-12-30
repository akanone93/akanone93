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
    Database(DbError),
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

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        match error {
            DbError::Unexpected { code } => refused(&code).unwrap_or(Self::Damaged("database")),
            error => Self::Database(error),
        }
    }
}

/// What the functions of the database refuse with a code of their own.
fn refused(code: &str) -> Option<Fault> {
    let own = match code {
        "S0002" => {
            return Some(Fault::General(GeneralError::InvalidRequest {
                field: "amount",
            }));
        }
        "S0004" => return Some(not_found()),
        "S0007" => return Some(Fault::General(GeneralError::KeyReused)),
        "S0018" => return Some(Fault::General(GeneralError::StoppedForSafety)),
        "S1250" => SettlementError::BatchState,
        "S1251" => SettlementError::NothingToPay,
        "S1257" => SettlementError::StatementGap,
        "S1258" => SettlementError::StatementNotSigned,
        "S1259" => SettlementError::ResolutionNotAllowed,
        "S1260" => SettlementError::EvidenceMissing,
        "S1261" => SettlementError::ExceptionDecided,
        "S1263" => SettlementError::OwnMoneyExceeded,
        _ => return None,
    };
    Some(Fault::Own(own))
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
