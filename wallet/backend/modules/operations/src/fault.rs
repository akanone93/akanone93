// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a function of the module did not do what it was asked for.

use core::time::Duration;

use kit_contract::{Halt, NoError, Refusal, Refused};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::OpsError;
use crate::peers::{Down, PeerFault};

pub(crate) const DAMAGED: Fault = Fault::General(GeneralError::StoppedForSafety);

#[derive(Debug)]
pub(crate) enum Fault {
    Own(OpsError),
    /// The refusal of another module, shown as it gave it (`OPS-034`).
    Passed(Box<Refused>),
    General(GeneralError),
    /// Kept for a debugger; it is never logged or passed on.
    Database(#[expect(dead_code, reason = "shown only in `Debug`")] DbError),
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<Down> for Fault {
    fn from(_: Down) -> Self {
        let after = Duration::from_secs(1);
        Self::General(GeneralError::DependencyUnavailable { after })
    }
}

impl From<PeerFault> for Fault {
    fn from(fault: PeerFault) -> Self {
        match fault {
            PeerFault::Down => Down.into(),
            PeerFault::Denied => Self::General(GeneralError::NotAllowed),
        }
    }
}

/// Nothing outside the own database has changed when a fault leaves an operation, so it
/// is a refusal.
pub(crate) fn refusal(fault: Fault) -> Refusal<OpsError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Passed(refused) => Refusal::Passed(*refused),
        Fault::Database(_) => {
            let after = Duration::from_secs(1);
            GeneralError::DependencyUnavailable { after }.into()
        }
    }
}

pub(crate) fn halt(fault: Fault) -> Halt<OpsError> {
    refusal(fault).into()
}

/// A refusal of the queue interface, which has no errors of its own.
pub(crate) fn queue_refusal(fault: &Fault) -> Refusal<NoError> {
    match *fault {
        Fault::General(error) => error.into(),
        Fault::Database(_) => {
            let after = Duration::from_secs(1);
            GeneralError::DependencyUnavailable { after }.into()
        }
        Fault::Own(_) | Fault::Passed(_) => GeneralError::StoppedForSafety.into(),
    }
}
