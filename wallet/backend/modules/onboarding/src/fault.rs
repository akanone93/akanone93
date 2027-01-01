// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a piece of work did not end well.

use core::time::Duration;

use kit_contract::{Refusal, Refused, Wire};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::OnboardingError;

pub(crate) enum Fault {
    Refused(OnboardingError),
    /// Another module refused; its code is passed on.
    Passed(Box<Refused>),
    General(GeneralError),
    Database(#[expect(dead_code, reason = "shown by no answer")] DbError),
    /// A value does not have the form that this program writes.
    Damaged(#[expect(dead_code, reason = "shown by no answer")] &'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// A service below did not answer; nothing is taken as a yes.
    pub(crate) const fn unanswered() -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<OnboardingError> for Fault {
    fn from(error: OnboardingError) -> Self {
        Self::Refused(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<OnboardingError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Passed(refused) => Refusal::Passed(*refused),
        // Nothing is known about the reason, and nothing was made final.
        Fault::Database(_) | Fault::Damaged(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
    }
}

/// A value of the interface from the JSON that is stored.
pub(crate) fn read<T: Wire>(json: &str) -> Result<T, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("row"))?;
    T::accept(value).map_err(|_| Fault::Damaged("row"))
}
