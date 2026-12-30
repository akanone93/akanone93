// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stops an operation inside the module.

use core::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::AccountError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Fault {
    #[error("{0}")]
    Refused(#[from] AccountError),
    #[error("{0}")]
    General(GeneralError),
    #[error("the database did not do the work")]
    Database(DbError),
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

/// When to try again where a source or the database did not answer.
const AGAIN: Duration = Duration::from_secs(5);

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// An object that does not exist, or is another's: one answer for both.
    pub(crate) const fn not_found() -> Self {
        Self::General(GeneralError::NotFound)
    }

    pub(crate) const fn down() -> Self {
        Self::General(GeneralError::DependencyUnavailable { after: AGAIN })
    }

    pub(crate) const fn unbuilt() -> Self {
        Self::General(GeneralError::FeatureDisabled)
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        match error {
            DbError::Unexpected { code } => match code.as_str() {
                "WA001" => AccountError::PeriodInvalid.into(),
                "WA002" => AccountError::MiniStatementLimit.into(),
                _ => Self::Damaged("database"),
            },
            other => Self::Database(other),
        }
    }
}

impl From<Fault> for Refusal<AccountError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Refused(error) => Self::Module(error),
            Fault::General(error) => error.into(),
            // Nothing was changed: the transaction did not end.
            Fault::Database(_) | Fault::Damaged(_) => {
                GeneralError::DependencyUnavailable { after: AGAIN }.into()
            }
        }
    }
}

impl From<Fault> for Halt<AccountError> {
    fn from(fault: Fault) -> Self {
        Refusal::from(fault).into()
    }
}
