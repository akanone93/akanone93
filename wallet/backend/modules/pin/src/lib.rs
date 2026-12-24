// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service as its only caller, the module `identity`, sees it.
//!
//! This crate holds definitions alone. The program is built from a source folder of its own and
//! makes its own code from `proto/wallet/v1/pin.proto`. The calls stand in
//! `docs/modules/identity.md` §4.3. Trait, types and the table of operations are generated.

mod interface;

use core::fmt;
use core::time::Duration;

pub use interface::*;

use std::sync::LazyLock;

use kit_contract::{ContractError, Fields, Misfit, Object, Reading, Refused, Rule, Value, detail};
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

/// The codes of the calls, by the names of the register.
const NAMES: [&str; 12] = [
    "PIN_WAIT",
    "PIN_LOCKED",
    "PIN_TOO_WEAK",
    "PIN_USED_BEFORE",
    "ENVELOPE_INVALID",
    "PIN_NOT_SET",
    "PIN_WRONG",
    "PIN_NOT_AVAILABLE",
    "PROOF_INVALID",
    "PIN_ENTRIES_DIFFER",
    "RECOVERY_WAITING",
    "GUARDIAN_NEEDED",
];

/// The service has no document of its own: its codes are those of its variants.
static OWN: LazyLock<Vec<Code>> = LazyLock::new(|| {
    let own = |code: &&Code| NAMES.iter().any(|name| code.reason() == *name);
    Identity::ALL.iter().filter(own).copied().collect()
});

/// A waiting time on the wire: whole seconds, such as `30 s`.
fn seconds(fields: &mut Fields, name: &'static str) -> Result<Duration, Misfit> {
    let text: kit_contract::Duration = fields.take(name)?;
    let number = text
        .as_str()
        .strip_suffix(" s")
        .and_then(|n| n.parse().ok());
    number.map(Duration::from_secs).ok_or(Misfit {
        field: name,
        rule: Rule::Form,
    })
}

impl ContractError for PinError {
    fn codes() -> Vec<Code> {
        OWN.clone()
    }

    fn documented() -> &'static [Code] {
        &OWN
    }

    fn build(code: Code, values: Object) -> Result<Option<Self>, Misfit> {
        if !OWN.contains(&code) {
            return Ok(None);
        }
        let values = Value::Object(values);
        let fields = &mut Fields::open("PinError", values, Reading::REQUEST)?;
        let error = match code.reason() {
            "PIN_WAIT" => Self::Wait {
                after: seconds(fields, "after")?,
            },
            "PIN_LOCKED" => Self::Locked,
            "PIN_TOO_WEAK" => Self::TooWeak,
            "PIN_USED_BEFORE" => Self::UsedBefore,
            "ENVELOPE_INVALID" => Self::EnvelopeInvalid,
            "PIN_NOT_SET" => Self::NotSet,
            "PIN_WRONG" => Self::Wrong {
                attempts_left: fields.take("attempts_left")?,
            },
            "PIN_NOT_AVAILABLE" => Self::NotAvailable {
                after: seconds(fields, "after")?,
            },
            "PROOF_INVALID" => Self::ProofInvalid,
            "PIN_ENTRIES_DIFFER" => Self::EntriesDiffer,
            "RECOVERY_WAITING" => Self::RecoveryWaiting {
                after: seconds(fields, "after")?,
            },
            "GUARDIAN_NEEDED" => Self::GuardianNeeded,
            _ => return Ok(None),
        };
        fields.close()?;
        Ok(Some(error))
    }

    fn below(_: Code, _: Object) -> Result<Option<Refused>, Misfit> {
        Ok(None)
    }

    fn details(&self) -> Object {
        let mut object = Object::new();
        match self {
            Self::Wait { after }
            | Self::NotAvailable { after }
            | Self::RecoveryWaiting { after } => {
                let text = format!("{} s", after.as_secs());
                object.insert("after".to_owned(), Value::String(text));
            }
            Self::Wrong { attempts_left } => detail(&mut object, "attempts_left", attempts_left),
            Self::Locked
            | Self::TooWeak
            | Self::UsedBefore
            | Self::EnvelopeInvalid
            | Self::NotSet
            | Self::ProofInvalid
            | Self::EntriesDiffer
            | Self::GuardianNeeded => {}
        }
        object
    }
}

/// The checks that every implementation of `PinApi` passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, PinError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, PinError>(bench, OPERATIONS, CASES, &[]).await
    }
}
