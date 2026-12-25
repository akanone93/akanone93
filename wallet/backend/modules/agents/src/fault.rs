// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What ends an operation early, and how the caller sees it.

use kit_contract::Refusal;
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::{AgentError, Unanswered};

/// When a request without an answer may be repeated.
const AGAIN: core::time::Duration = core::time::Duration::from_secs(5);

#[derive(Debug)]
pub(crate) enum Fault {
    Own(AgentError),
    General(GeneralError),
    Db,
}

impl From<DbError> for Fault {
    fn from(_: DbError) -> Self {
        Self::Db
    }
}

impl From<AgentError> for Fault {
    fn from(error: AgentError) -> Self {
        Self::Own(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

/// A question without an answer ends the operation; nothing is taken as a yes.
impl From<Unanswered> for Fault {
    fn from(_: Unanswered) -> Self {
        Self::General(GeneralError::DependencyUnavailable { after: AGAIN })
    }
}

impl From<Fault> for Refusal<AgentError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::from(error),
            Fault::General(error) => Self::from(error),
            Fault::Db => Self::from(GeneralError::DependencyUnavailable { after: AGAIN }),
        }
    }
}

/// A stored or answered value that cannot be.
pub(crate) const DAMAGED: Fault = Fault::General(GeneralError::StoppedForSafety);
/// The object does not exist, or the caller may not know that it does.
pub(crate) const NOT_FOUND: Fault = Fault::General(GeneralError::NotFound);
/// The state does not allow the change any more.
pub(crate) const CHANGED: Fault = Fault::General(GeneralError::ChangedMeanwhile);
