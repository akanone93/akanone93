// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why something was not done.

use core::time::Duration;

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::{GeneralError, RecordId, UnknownCode, Unresolved};
use kit_ids::SessionId;

use crate::StaffError;

/// Why something was not done.
#[derive(Debug)]
pub(crate) enum Fault {
    Refused(StaffError),
    General(GeneralError),
    Database(DbError),
    Damaged,
}

impl Fault {
    /// A part outside gave no clear answer.
    pub(crate) const fn unanswered() -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(30),
        })
    }

    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<StaffError> for Fault {
    fn from(error: StaffError) -> Self {
        Self::Refused(error)
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<StaffError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        // Nothing is known about the reason, and nothing was made final.
        Fault::Database(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::Damaged => GeneralError::StoppedForSafety.into(),
    }
}

/// The end of an operation that commits by itself. A commit without an answer stays unknown
/// and names the cause under which the change stands, if it stands.
pub(crate) fn halt(fault: Fault) -> Halt<StaffError> {
    if let Fault::Database(DbError::OutcomeUnknown { cause }) = &fault {
        let record = SessionId::from_bytes(*cause.as_bytes())
            .ok()
            .and_then(|id| RecordId::parse(&id.to_string()));
        if let Some(record) = record {
            return Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record).into();
        }
    }
    refusal(fault).into()
}
