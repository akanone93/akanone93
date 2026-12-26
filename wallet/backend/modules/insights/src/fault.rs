// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why something was not done, and how it leaves the module.

use std::time::Duration;

use kit_contract::Refusal;
use kit_db::{Constraint, DbError};
use kit_errors::GeneralError;

use crate::InsightError;
use crate::Unavailable;

/// Why insights did not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// The module refuses, with a code of its own.
    #[error("{0}")]
    Refused(#[from] InsightError),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// More rows than a sum is made from: a part of them would give a wrong figure.
    #[error("too many rows for a whole figure")]
    TooMany,
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// An object that does not exist or belongs to somebody else: the two look the same.
    pub(crate) const fn not_found() -> Self {
        Self::General(GeneralError::NotFound)
    }

    pub(crate) const fn changed() -> Self {
        Self::General(GeneralError::ChangedMeanwhile)
    }

    pub(crate) const fn no_consent() -> Self {
        Self::Refused(InsightError::ConsentRequired)
    }
}

impl From<Unavailable> for Fault {
    fn from(_: Unavailable) -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        })
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<InsightError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        // Two at the same time met a rule of the database; nothing of this one stands.
        Fault::Database(DbError::Refused {
            kind: Constraint::Unique,
            ..
        }) => GeneralError::ChangedMeanwhile.into(),
        Fault::Database(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::TooMany | Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
    }
}
