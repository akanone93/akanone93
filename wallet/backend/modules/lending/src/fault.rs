// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a function of the module did not do what it was asked for.

use core::time::Duration;

use kit_contract::Refusal;
use kit_db::DbError;
use kit_errors::GeneralError;
use parties::PartyError;

use crate::LendingError;

pub(crate) enum Fault {
    Own(LendingError),
    General(GeneralError),
    Party(PartyError),
    Database(DbError),
    /// A stored value does not have the form that this program writes.
    Damaged,
}

impl Fault {
    /// A part that the module needs did not answer.
    pub(crate) const fn down() -> Self {
        let after = Duration::from_secs(1);
        Self::General(GeneralError::DependencyUnavailable { after })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<LendingError> for Fault {
    fn from(error: LendingError) -> Self {
        Self::Own(error)
    }
}

/// The refusal of an operation that reads, or that has changed nothing.
pub(crate) fn refusal(fault: Fault) -> Refusal<LendingError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Party(error) => Refusal::from(Refusal::<PartyError>::from(error).pass()),
        Fault::Database(error) => {
            let general = error.general().unwrap_or(GeneralError::StoppedForSafety);
            general.into()
        }
        Fault::Damaged => GeneralError::StoppedForSafety.into(),
    }
}
