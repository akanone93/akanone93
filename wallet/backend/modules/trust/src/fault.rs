// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What can go wrong inside the module, and how it leaves it.

use core::fmt;
use core::time::Duration;

use kit_contract::{Halt, NoError, Refusal};
use kit_db::DbError;
use kit_errors::{Failure, GeneralError};

use crate::TrustError;

#[derive(Debug)]
pub(crate) enum Fault {
    Own(TrustError),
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

impl Fault {
    /// For an interface that has no refusals of its own.
    pub(crate) fn passed(self) -> Refusal<NoError> {
        match Refusal::from(self) {
            Refusal::Passed(refused) => Refusal::Passed(refused),
            Refusal::Module(error) => Refusal::Passed(Failure::internal(error).into()),
        }
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<TrustError> for Fault {
    fn from(error: TrustError) -> Self {
        Self::Own(error)
    }
}

impl From<Fault> for Refusal<TrustError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::Module(error),
            Fault::General(error) => Self::from(error),
            Fault::Database(error) => Self::Passed(Failure::internal(error).into()),
            Fault::Damaged(what) => Self::Passed(Failure::internal(Damaged(what)).into()),
        }
    }
}

impl From<Fault> for Halt<TrustError> {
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

impl fmt::Display for Damaged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "damaged: {}", self.0)
    }
}

impl core::error::Error for Damaged {}
