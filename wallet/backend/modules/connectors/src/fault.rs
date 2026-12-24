// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a function of the module did not do what it was asked for.

use core::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::ConnectorError;

#[derive(Debug)]
pub(crate) enum Fault {
    Own(ConnectorError),
    General(GeneralError),
    /// Kept for a debugger; it is never logged or passed on.
    Database(#[expect(dead_code, reason = "shown only in `Debug`")] DbError),
    Damaged,
}

impl Fault {
    #[expect(dead_code, reason = "used by the calls")]
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<ConnectorError> for Fault {
    fn from(error: ConnectorError) -> Self {
        Self::Own(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<ConnectorError> {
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

/// The end of an operation that acts, for a fault before anything has left.
#[expect(dead_code, reason = "used by the calls")]
pub(crate) fn halt(fault: Fault) -> Halt<ConnectorError> {
    match fault {
        Fault::Own(error) => error.into(),
        other => Halt::from(refusal(other)),
    }
}
