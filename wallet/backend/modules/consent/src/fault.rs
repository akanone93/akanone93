// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a piece of work did not end well.

use core::time::Duration;

use kit_contract::{Refusal, Wire};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::ConsentError;

pub(crate) enum Fault {
    Refused(ConsentError),
    General(GeneralError),
    Database(#[expect(dead_code, reason = "shown by no answer")] DbError),
    /// A value does not have the form that this program writes.
    Damaged(#[expect(dead_code, reason = "shown by no answer")] &'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<ConsentError> for Fault {
    fn from(error: ConsentError) -> Self {
        Self::Refused(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<ConsentError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        // Nothing is known about the reason, and nothing was made final.
        Fault::Database(_) | Fault::Damaged(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
    }
}

/// A value of the interface from the JSON that the database writes.
pub(crate) fn read<T: Wire>(json: &str) -> Result<T, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("row"))?;
    T::accept(value).map_err(|_| Fault::Damaged("row"))
}
