// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a function of the module did not do what it was asked for.

use std::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::RiskError;

#[derive(Debug)]
pub(crate) enum Fault {
    Own(RiskError),
    General(GeneralError),
    /// Kept for a debugger; it is never logged or passed on.
    Database(#[expect(dead_code, reason = "shown only in `Debug`")] DbError),
    Damaged,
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

pub(crate) fn refusal(fault: Fault) -> Refusal<RiskError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Database(_) => {
            let after = Duration::from_secs(1);
            GeneralError::DependencyUnavailable { after }.into()
        }
        Fault::Damaged => GeneralError::StoppedForSafety.into(),
    }
}

/// The end of a decision. No fault ever becomes an answer (`RSK-002`).
pub(crate) fn halt(fault: Fault) -> Halt<RiskError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => Halt::from(Refusal::<RiskError>::from(error)),
        Fault::Database(_) | Fault::Damaged => RiskError::DecisionNotAvailable.into(),
    }
}
