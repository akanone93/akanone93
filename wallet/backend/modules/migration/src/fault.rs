// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stops an operation, and how it leaves the module.

use core::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::{GeneralError, UnknownCode, Unresolved};
use kit_errors::{RecordId, ToRead};

use crate::MigrationError;

/// A row or answer that cannot be what the module wrote.
pub(crate) const DAMAGED: Fault = Fault::General(GeneralError::StoppedForSafety);

/// Why something was not done.
#[derive(Debug)]
pub(crate) enum Fault {
    /// An error of this module.
    Own(MigrationError),
    /// A general error.
    General(GeneralError),
    /// Kept for a debugger; it is never logged or passed on.
    Database(DbError),
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<MigrationError> for Fault {
    fn from(error: MigrationError) -> Self {
        Self::Own(error)
    }
}

impl Fault {
    /// A part that the module needs did not answer.
    pub(crate) const fn down() -> Self {
        let after = Duration::from_secs(1);
        Self::General(GeneralError::DependencyUnavailable { after })
    }

    /// A field of the request that does not fit.
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

fn general(error: &DbError) -> GeneralError {
    error.general().unwrap_or(GeneralError::StoppedForSafety)
}

/// The refusal of an operation that changes only the own database.
pub(crate) fn refusal(fault: Fault) -> Refusal<MigrationError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Database(error) => general(&error).into(),
    }
}

/// The end of an operation with several steps: a commit whose result is not known stays
/// unknown, and the run is what tells.
pub(crate) fn halt(fault: Fault, record: &str) -> Halt<MigrationError> {
    if let (Fault::Database(DbError::OutcomeUnknown { .. }), Some(record)) =
        (&fault, RecordId::parse(record))
    {
        let read = ToRead::from(record);
        return Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, read).into();
    }
    refusal(fault).into()
}
