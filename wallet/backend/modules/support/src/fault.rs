// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What can go wrong inside the module, and how it leaves it.

use core::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::{Failure, GeneralError};

use crate::SupportError;

#[derive(Debug)]
pub(crate) enum Fault {
    Own(SupportError),
    General(GeneralError),
    Database(DbError),
    Damaged(&'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// Another part did not answer.
    pub(crate) const fn unanswered() -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(5),
        })
    }

    pub(crate) const fn not_found() -> Self {
        Self::General(GeneralError::NotFound)
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<SupportError> for Fault {
    fn from(error: SupportError) -> Self {
        Self::Own(error)
    }
}

impl From<Fault> for Refusal<SupportError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::Module(error),
            Fault::General(error) => Self::from(error),
            Fault::Database(error) => Self::Passed(Failure::internal(error).into()),
            Fault::Damaged(what) => Self::Passed(Failure::internal(Damaged(what)).into()),
        }
    }
}

impl From<Fault> for Halt<SupportError> {
    fn from(fault: Fault) -> Self {
        match Refusal::from(fault) {
            Refusal::Module(error) => Self::Module(error),
            Refusal::Passed(refused) => Self::Passed(refused),
        }
    }
}

/// A stored value that the module did not write so.
#[derive(Debug)]
struct Damaged(&'static str);

impl core::fmt::Display for Damaged {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "damaged: {}", self.0)
    }
}

impl core::error::Error for Damaged {}

/// Why work of the program did not get done; it is tried again.
#[derive(Debug)]
pub struct SweepFailed(Refusal<SupportError>);

impl core::fmt::Display for SweepFailed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "support work failed: {:?}", self.0)
    }
}

impl core::error::Error for SweepFailed {}

impl From<Fault> for SweepFailed {
    fn from(fault: Fault) -> Self {
        Self(fault.into())
    }
}
