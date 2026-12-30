// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why the work inside the module stops, and what the caller learns of it.

use kit_contract::{Halt, Refusal};
use kit_db::DbError;
use kit_errors::{GeneralError, RecordId, UnknownCode, Unresolved};
use kit_ids::SavingsId;

use crate::SavingsError;
use crate::ports::Unanswered;

#[derive(Debug)]
pub(crate) enum Fault {
    Own(SavingsError),
    General(GeneralError),
    Db,
    /// No answer before anything was done outside.
    Unanswered,
    /// No answer after a step outside may have happened: the record has to be read.
    Pending(SavingsId),
    /// A stored or answered value that cannot be.
    Damaged,
}

impl From<DbError> for Fault {
    fn from(_: DbError) -> Self {
        Self::Db
    }
}

impl From<SavingsError> for Fault {
    fn from(error: SavingsError) -> Self {
        Self::Own(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

impl From<Unanswered> for Fault {
    fn from(_: Unanswered) -> Self {
        Self::Unanswered
    }
}

/// Refused as if it did not exist: also the object of somebody else.
pub(crate) const NOT_FOUND: Fault = Fault::General(GeneralError::NotFound);

pub(crate) fn refusal(fault: Fault) -> Refusal<SavingsError> {
    match fault {
        Fault::Own(error) => error.into(),
        Fault::General(error) => error.into(),
        Fault::Unanswered | Fault::Pending(_) => GeneralError::ReducedService.into(),
        Fault::Db | Fault::Damaged => GeneralError::StoppedForSafety.into(),
    }
}

pub(crate) fn halt(fault: Fault) -> Halt<SavingsError> {
    if let Fault::Pending(id) = fault
        && let Some(record) = RecordId::parse(&id.to_string())
    {
        return Halt::Unknown(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record));
    }
    refusal(fault).into()
}
