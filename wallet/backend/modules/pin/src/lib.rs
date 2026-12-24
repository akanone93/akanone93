// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service as its only caller, the module `identity`, sees it.
//!
//! This crate holds definitions alone. The program is built from a source folder of its own and
//! makes its own code from `proto/wallet/v1/pin.proto`. The calls stand in
//! `docs/modules/identity.md` §4.3.

use core::fmt;
use core::time::Duration;

use kit_errors::codes::identity::Identity;
use kit_errors::{Class, Code, ModuleError, Registered, Retry, Statement};

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// Why the PIN service refuses. No PIN is set and no proof is signed when it does.
#[derive(Clone, PartialEq, Eq)]
pub enum PinError {
    /// A waiting time runs. Every PIN is refused, also the right one, and none is counted.
    Wait {
        /// The rest of the waiting time.
        after: Duration,
    },
    /// The PIN is locked until a recovery is completed.
    Locked,
    /// The new PIN is easy to guess.
    TooWeak,
    /// The new PIN is one of the last ones.
    UsedBefore,
    /// The envelope does not fit the call. No PIN was compared and no attempt is lost.
    EnvelopeInvalid,
    /// The person has never set a PIN.
    NotSet,
    /// The PIN is wrong. The attempt was stored before the PIN was compared.
    Wrong {
        /// Attempts left until the lock.
        attempts_left: u32,
    },
    /// The keys of the service do not answer. No attempt is lost.
    NotAvailable {
        /// When the same call may be repeated.
        after: Duration,
    },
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
}

impl PinError {
    const fn next_step(&self) -> Option<&'static str> {
        match self {
            Self::Locked => Some("access/recovery_start"),
            Self::TooWeak | Self::UsedBefore | Self::NotSet | Self::EntriesDiffer => {
                Some("access/pin_choice")
            }
            Self::ProofInvalid => Some("access/further_proof"),
            Self::RecoveryWaiting { .. } => Some("access/recovery_state"),
            Self::GuardianNeeded => Some("access/waiting_for_phone"),
            Self::Wait { .. }
            | Self::EnvelopeInvalid
            | Self::Wrong { .. }
            | Self::NotAvailable { .. } => None,
        }
    }
}

impl ModuleError for PinError {
    type Code = Identity;

    fn statement(&self) -> Statement<Identity> {
        use {Class as C, Identity as I, Retry as R};
        let (code, class, retry) = match self {
            Self::Wait { after } => (I::PIN_WAIT, C::ResourceExhausted, R::After(*after)),
            Self::Locked => (I::PIN_LOCKED, C::PermissionDenied, R::No),
            Self::TooWeak => (I::PIN_TOO_WEAK, C::InvalidArgument, R::NewIntention),
            Self::UsedBefore => (I::PIN_USED_BEFORE, C::InvalidArgument, R::NewIntention),
            Self::EnvelopeInvalid => (I::ENVELOPE_INVALID, C::InvalidArgument, R::NewIntention),
            Self::NotSet => (I::PIN_NOT_SET, C::FailedPrecondition, R::NewIntention),
            Self::Wrong { attempts_left } => (
                I::pin_wrong(*attempts_left),
                C::Unauthenticated,
                R::NewIntention,
            ),
            Self::NotAvailable { after } => {
                (I::PIN_NOT_AVAILABLE, C::Unavailable, R::After(*after))
            }
            Self::ProofInvalid => (I::PROOF_INVALID, C::Unauthenticated, R::NewIntention),
            Self::EntriesDiffer => (I::PIN_ENTRIES_DIFFER, C::InvalidArgument, R::NewIntention),
            Self::RecoveryWaiting { after } => {
                (I::RECOVERY_WAITING, C::FailedPrecondition, R::After(*after))
            }
            Self::GuardianNeeded => (I::GUARDIAN_NEEDED, C::FailedPrecondition, R::NewIntention),
        };
        Statement {
            code,
            class,
            retry,
            next_step: self.next_step(),
        }
    }
}

impl fmt::Display for PinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code: Code = Registered::from(self.statement().code).code();
        write!(f, "{code} {}", code.reason())
    }
}

impl fmt::Debug for PinError {
    /// Leaves out the values.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for PinError {}
