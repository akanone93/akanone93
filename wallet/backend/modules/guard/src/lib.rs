// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Permits for money that leaves, and the registers with which the guard checks the evidence.
//!
//! Other modules see [`GuardError`]. The operations stand in `proto/wallet/v1/guard.proto`, the
//! service of the gates in `proto/connector/v1/gate.proto`.

mod interface;

pub use interface::*;

use core::fmt;
use core::time::Duration;

use kit_contract::{ContractError, Fields, Misfit, Object, Reading, Refused, Rule, Value};
use kit_errors::codes::guard::Guard;
use kit_errors::{Class, Code, ModuleError, Registered, Retry, Statement};

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// Why the guard refuses. No permit exists when it does. A permit whose answer was lost is no
/// refusal and therefore no variant: `GetPermit` tells.
///
/// No variant says which check of a signature or statement has failed; only the watch learns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardError {
    /// Signature, form, time or cell of the instruction is wrong.
    InstructionInvalid,
    /// A stop order applies.
    Stopped,
    /// The evidence is not of a class for this type and exit.
    ClassNotAllowed,
    /// Signature, key, PIN proof, mandate, rule or signature of the staff is not valid.
    EvidenceInvalid,
    /// The confirmed content is not what the instruction says.
    ContentDiffers,
    /// The confirmation was used before.
    AlreadyUsed,
    /// The account does not belong to the payer.
    NotOwner,
    /// Not enough money is proven yet.
    NotCovered {
        /// Time after which a new instruction can succeed.
        wait: Duration,
    },
    /// A cap is reached.
    CapReached {
        /// Time after which it is possible again.
        wait: Duration,
    },
    /// The approval key is not in the register.
    KeyUnknown,
    /// Too many keys are new; this one stands in the waiting list.
    KeyWaiting {
        /// Time after which the key can be used.
        wait: Duration,
    },
    /// The payout account is not active yet.
    DestinationWaiting {
        /// Time after which the account can be used.
        wait: Duration,
    },
    /// The enrolment has no valid PIN proof for this key.
    EnrolmentInvalid,
    /// The policy is outside the hard bounds, or a signature is missing.
    PolicyRefused,
    /// The guard cannot decide now, and has given no permit.
    GuardUnavailable {
        /// Time after which the same instruction may be sent again.
        wait: Duration,
    },
}

/// A statement without a next step.
const fn refusal(code: Guard, class: Class, retry: Retry) -> Statement<Guard> {
    Statement {
        code,
        class,
        retry,
        next_step: None,
    }
}

impl ModuleError for GuardError {
    type Code = Guard;

    fn statement(&self) -> Statement<Guard> {
        use Class::{
            AlreadyExists, FailedPrecondition, PermissionDenied, Unauthenticated, Unavailable,
        };
        use Retry::{After, NewIntention, No};
        match *self {
            Self::InstructionInvalid => refusal(Guard::INSTRUCTION_INVALID, Unauthenticated, No),
            Self::Stopped => refusal(Guard::STOPPED, FailedPrecondition, No),
            Self::ClassNotAllowed => refusal(Guard::CLASS_NOT_ALLOWED, PermissionDenied, No),
            Self::EvidenceInvalid => {
                refusal(Guard::EVIDENCE_INVALID, Unauthenticated, NewIntention)
            }
            Self::ContentDiffers => refusal(Guard::CONTENT_DIFFERS, PermissionDenied, No),
            Self::AlreadyUsed => refusal(Guard::ALREADY_USED, AlreadyExists, No),
            Self::NotOwner => refusal(Guard::NOT_OWNER, PermissionDenied, No),
            Self::NotCovered { wait } => {
                refusal(Guard::NOT_COVERED, FailedPrecondition, After(wait))
            }
            // The page that shows the quiet period with its end.
            Self::CapReached { wait } => Statement {
                next_step: Some("security/safety"),
                ..refusal(Guard::CAP_REACHED, FailedPrecondition, After(wait))
            },
            Self::KeyUnknown => refusal(Guard::KEY_UNKNOWN, FailedPrecondition, NewIntention),
            Self::KeyWaiting { wait } => {
                refusal(Guard::KEY_WAITING, FailedPrecondition, After(wait))
            }
            Self::DestinationWaiting { wait } => {
                refusal(Guard::DESTINATION_WAITING, FailedPrecondition, After(wait))
            }
            Self::EnrolmentInvalid => {
                refusal(Guard::ENROLMENT_INVALID, Unauthenticated, NewIntention)
            }
            Self::PolicyRefused => refusal(Guard::POLICY_REFUSED, FailedPrecondition, No),
            Self::GuardUnavailable { wait } => {
                refusal(Guard::GUARD_UNAVAILABLE, Unavailable, After(wait))
            }
        }
    }
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = Registered::from(self.statement().code).code();
        write!(f, "{code} {}", code.reason())
    }
}

impl core::error::Error for GuardError {}

/// Every variant, with a wait of nothing where one carries it.
const VARIANTS: [GuardError; 15] = {
    use GuardError as E;
    let wait = Duration::ZERO;
    [
        E::InstructionInvalid,
        E::Stopped,
        E::ClassNotAllowed,
        E::EvidenceInvalid,
        E::ContentDiffers,
        E::AlreadyUsed,
        E::NotOwner,
        E::NotCovered { wait },
        E::CapReached { wait },
        E::KeyUnknown,
        E::KeyWaiting { wait },
        E::DestinationWaiting { wait },
        E::EnrolmentInvalid,
        E::PolicyRefused,
        E::GuardUnavailable { wait },
    ]
};

impl GuardError {
    const fn clone_of(&self) -> Self {
        *self
    }

    fn wait_mut(&mut self) -> Option<&mut Duration> {
        match self {
            Self::NotCovered { wait }
            | Self::CapReached { wait }
            | Self::KeyWaiting { wait }
            | Self::DestinationWaiting { wait }
            | Self::GuardUnavailable { wait } => Some(wait),
            _ => None,
        }
    }
}

/// A waiting time on the wire: whole seconds, such as `30 s`.
fn seconds(fields: &mut Fields) -> Result<Duration, Misfit> {
    let text: kit_contract::Duration = fields.take("after")?;
    let number = text.as_str().strip_suffix(" s");
    let number = number.and_then(|n| n.parse().ok());
    number.map(Duration::from_secs).ok_or(Misfit {
        field: "after",
        rule: Rule::Form,
    })
}

impl ContractError for GuardError {
    fn codes() -> Vec<Code> {
        Guard::ALL.to_vec()
    }

    fn documented() -> &'static [Code] {
        Guard::ALL
    }

    fn build(code: Code, values: Object) -> Result<Option<Self>, Misfit> {
        let own = |e: &Self| Registered::from(e.statement().code).code() == code;
        let Some(mut error) = VARIANTS.into_iter().find(own) else {
            return Ok(None);
        };
        let values = Value::Object(values);
        let fields = &mut Fields::open("GuardError", values, Reading::REQUEST)?;
        if let Some(wait) = error.wait_mut() {
            *wait = seconds(fields)?;
        }
        fields.close()?;
        Ok(Some(error))
    }

    fn below(_: Code, _: Object) -> Result<Option<Refused>, Misfit> {
        Ok(None)
    }

    fn details(&self) -> Object {
        let mut object = Object::new();
        if let Some(wait) = self.clone_of().wait_mut() {
            let text = format!("{} s", wait.as_secs());
            object.insert("after".to_owned(), Value::String(text));
        }
        object
    }
}

/// The checks that every implementation of [`GuardApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, GuardError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, GuardError>(bench, OPERATIONS, CASES, &[]).await
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use kit_errors::codes::guard::Guard;
    use kit_errors::{ModuleError, Registered};

    use super::{CASES, GuardError};

    /// One value of each variant, in the order of the codes.
    fn all() -> [GuardError; 15] {
        let wait = Duration::from_secs(60);
        [
            GuardError::InstructionInvalid,
            GuardError::Stopped,
            GuardError::ClassNotAllowed,
            GuardError::EvidenceInvalid,
            GuardError::ContentDiffers,
            GuardError::AlreadyUsed,
            GuardError::NotOwner,
            GuardError::NotCovered { wait },
            GuardError::CapReached { wait },
            GuardError::KeyUnknown,
            GuardError::KeyWaiting { wait },
            GuardError::DestinationWaiting { wait },
            GuardError::EnrolmentInvalid,
            GuardError::PolicyRefused,
            GuardError::GuardUnavailable { wait },
        ]
    }

    // Verifies: ARC-060.
    #[test]
    fn every_registered_code_has_one_variant_and_a_case() {
        let codes = all().map(|error| Registered::from(error.statement().code).code());
        assert_eq!(codes.as_slice(), Guard::ALL);
        for code in codes {
            let wanted = format!("\"refusal\": {{\"code\": \"{code}\"");
            assert!(CASES.contains(&wanted), "no case for {code}");
        }
    }
}
