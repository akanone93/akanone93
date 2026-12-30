// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a function of the ledger did not do what it was asked for.

use kit_db::{Constraint, DbError};
use kit_errors::GeneralError;

use crate::LedgerError;

/// Why nothing was done. Nothing was stored in any of these cases.
///
/// After `Refused` and `General` the transaction of the caller can go on, except after
/// [`post_all`](crate::Ledger::post_all), which may have taken it back. After every other
/// fault it cannot be completed.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// The ledger refuses, with a code of its own.
    #[error("{0}")]
    Refused(#[from] LedgerError),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[source] DbError),
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

impl Fault {
    /// The refusal of a field, by its name in the interface.
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        match &error {
            // Two transactions used one key at the same moment for different things.
            DbError::Refused {
                kind: Constraint::Unique,
                name,
            } if name == "hold_change_once" => Self::General(GeneralError::KeyReused),
            _ => Self::Database(error),
        }
    }
}
