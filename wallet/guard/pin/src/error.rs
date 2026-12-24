// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a call was refused.

use std::fmt;
use std::time::Duration;

/// Why the service refuses. Then no PIN was set and no proof was made, and nothing in the error
/// tells a PIN, a person or a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinError {
    /// A waiting time runs. Every PIN is refused, also the right one, and none is counted.
    Wait {
        /// The rest of the waiting time.
        after: Duration,
    },
    /// The PIN is locked until a recovery is completed.
    Locked,
    /// The new PIN is easy to guess, or does not have the length that is asked for.
    TooWeak,
    /// The new PIN is one of the last ones.
    UsedBefore,
    /// The envelope does not fit the call. No PIN was compared and no attempt is lost.
    EnvelopeInvalid,
    /// The person has no PIN.
    NotSet,
    /// The PIN is wrong. The attempt was stored before the PIN was compared.
    Wrong {
        /// Attempts left until the lock.
        attempts_left: u32,
    },
    /// Something that the service needs does not answer. The same call may be repeated.
    NotAvailable(Missing),
    /// A proof or a signature does not hold, or the proofs are no accepted set.
    ProofInvalid,
    /// The two entries of the new PIN differ. No PIN is set and no attempt is lost.
    EntriesDiffer,
    /// The waiting time of the recovery is not over on the clock of the service.
    RecoveryWaiting {
        /// The rest of the waiting time.
        after: Duration,
    },
    /// The evidence of the guardian is missing.
    GuardianNeeded,
    /// The idempotency key belongs to a call with other content.
    KeyReused,
    /// The service level of the cell allows no new phone and no new PIN.
    ReducedService,
    /// A stop order covers the person or the phone.
    Stopped,
}

/// What did not answer. It is for the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Missing {
    /// The database.
    Database,
    /// The key service.
    KeyService,
    /// Clock, random generator or processor.
    Machine,
}

impl PinError {
    /// Code and reason of the catalogue of errors.
    #[must_use]
    pub const fn code(&self) -> (&'static str, &'static str) {
        match self {
            Self::Wait { .. } => ("WLT-1352", "PIN_WAIT"),
            Self::Locked => ("WLT-1353", "PIN_LOCKED"),
            Self::TooWeak => ("WLT-1354", "PIN_TOO_WEAK"),
            Self::UsedBefore => ("WLT-1355", "PIN_USED_BEFORE"),
            Self::EnvelopeInvalid => ("WLT-1356", "ENVELOPE_INVALID"),
            Self::NotSet => ("WLT-1357", "PIN_NOT_SET"),
            Self::Wrong { .. } => ("WLT-1358", "PIN_WRONG"),
            Self::NotAvailable(_) => ("WLT-1359", "PIN_NOT_AVAILABLE"),
            Self::ProofInvalid => ("WLT-1365", "PROOF_INVALID"),
            Self::EntriesDiffer => ("WLT-1366", "PIN_ENTRIES_DIFFER"),
            Self::RecoveryWaiting { .. } => ("WLT-1422", "RECOVERY_WAITING"),
            Self::GuardianNeeded => ("WLT-1432", "GUARDIAN_NEEDED"),
            Self::KeyReused => ("WLT-0007", "KEY_REUSED"),
            Self::ReducedService => ("WLT-0017", "REDUCED_SERVICE"),
            Self::Stopped => ("WLT-0018", "STOPPED_FOR_SAFETY"),
        }
    }
}

impl fmt::Display for PinError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (code, reason) = self.code();
        write!(out, "{code} {reason}")
    }
}

impl std::error::Error for PinError {}

/// The driver's message can name values of a row, so only the kind of fault is kept.
impl From<tokio_postgres::Error> for PinError {
    fn from(_: tokio_postgres::Error) -> Self {
        Self::NotAvailable(Missing::Database)
    }
}

impl From<deadpool_postgres::PoolError> for PinError {
    fn from(_: deadpool_postgres::PoolError) -> Self {
        Self::NotAvailable(Missing::Database)
    }
}

impl From<crate::KeyFault> for PinError {
    fn from(_: crate::KeyFault) -> Self {
        Self::NotAvailable(Missing::KeyService)
    }
}

impl From<crate::NoSource> for PinError {
    fn from(_: crate::NoSource) -> Self {
        Self::NotAvailable(Missing::Machine)
    }
}
