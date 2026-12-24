// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in, phones, sessions, confirmations, payer codes and recovery.
//!
//! Other modules see [`IdentityError`] and the samples in [`CASES`]. The operations stand in
//! `docs/modules/identity.md` and `proto/wallet/v1/identity.proto`.

use core::fmt;
use core::time::Duration;

use kit_errors::codes::identity::Identity;
use kit_errors::{Class, Code, ModuleError, Registered, Retry, Statement};
use kit_ids::{ApprovalId, DeviceId};

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// Why the sign-in refuses. Nothing is granted when it does; a wrong try stays counted.
#[derive(Clone, PartialEq, Eq)]
pub enum IdentityError {
    /// The sign-in failed before the first good proof. The cause is never named.
    SignInFailed,
    /// The risk check refused.
    RefusedByCheck,
    /// A waiting time runs. Every PIN is refused, also the right one, and none is counted.
    PinWait {
        /// The rest of the waiting time.
        after: Duration,
    },
    /// The PIN is locked until a recovery is completed.
    PinLocked,
    /// The new PIN is easy to guess.
    PinTooWeak,
    /// The new PIN is one of the last ones.
    PinUsedBefore,
    /// The envelope does not fit the call. No PIN was compared and no attempt is lost.
    EnvelopeInvalid,
    /// The person has never set a PIN.
    PinNotSet,
    /// The PIN is wrong.
    PinWrong {
        /// Attempts left until the lock.
        attempts_left: u32,
    },
    /// The PIN service or its keys do not answer. No attempt is lost.
    PinNotAvailable {
        /// When the same request may be repeated.
        after: Duration,
    },
    /// The fingers or faces of the phone have changed, so its approval key has ended.
    BiometricsChanged,
    /// The code by SMS is wrong, old or used up.
    SmsCodeWrong,
    /// The SIM has changed or could not be checked, so that a code by SMS does not count.
    SmsCodeNotAccepted,
    /// The face check found no match or no living person.
    FaceCheckFailed,
    /// The passkey does not hold, or belongs to another address.
    PasskeyInvalid,
    /// An enrolment or a proof does not hold.
    ProofInvalid,
    /// The two entries of the new PIN differ. No PIN is set and no attempt is lost.
    PinEntriesDiffer,
    /// The phone is not registered for this person, or a session came with the key of another.
    DeviceNotTrusted,
    /// The person has the largest number of phones and has to name the one to be replaced.
    DeviceLimit {
        /// The phones of which one has to go.
        device_ids: Vec<DeviceId>,
    },
    /// The phone is blocked.
    DeviceBlocked,
    /// Too many persons use the phone.
    TooManyPersons,
    /// The person who was asked said no.
    RequestDenied,
    /// The person who was asked did not answer in time.
    RequestUnanswered,
    /// Proofs are missing.
    MoreProofNeeded {
        /// Codes of the proofs that would help.
        kinds: Vec<&'static str>,
    },
    /// The session has ended.
    SignedOut {
        /// Code of the end of the session.
        reason: &'static str,
    },
    /// The session is locked until finger, face or PIN is given.
    SessionLocked,
    /// The bank's own sign-in failed or cannot be reached. No other way takes its place.
    ExternalSignInFailed,
    /// The person of the bank's own sign-in is not linked.
    ExternalNotLinked,
    /// Another request has used the approval.
    ApprovalUsed,
    /// The lifetime of the approval is over.
    ApprovalExpired,
    /// The way of the confirmation does not count for this action.
    MethodNotAccepted {
        /// Codes of the ways that count.
        methods: Vec<&'static str>,
    },
    /// The cooling-off runs.
    CoolingOff {
        /// The rest of the cooling-off.
        after: Duration,
    },
    /// The risk check holds the step until staff have looked at it.
    UnderReview,
    /// The number was changed as often as it may be.
    PhoneChangeLimit,
    /// The payer code is unknown, wrong, used or old. The answer does not say which.
    PayerCodeInvalid,
    /// The payer code does not cover purpose, place or total.
    PayerCodeMismatch,
    /// The sign-in in the browser was stopped.
    WebSignInFailed,
    /// Another recovery of the person is open.
    RecoveryOpen {
        /// The open recovery, so that it can be stopped.
        recovery_id: ApprovalId,
        /// Code of its state.
        state: &'static str,
    },
    /// No set of proofs is possible; a branch has to help.
    RecoveryNotPossible,
    /// The waiting time or the review of the recovery is not over.
    RecoveryWaiting {
        /// The rest of the waiting time; absent while staff decide.
        after: Option<Duration>,
    },
    /// Who started or confirmed a recovery may not decide it.
    SamePerson,
    /// The code of the person is wrong, late or used.
    PersonCodeInvalid,
    /// The access is blocked or closed. Said only after a good proof.
    AccessBlocked,
    /// Something followed the dialled code. It was neither checked nor stored.
    PinInDialString,
    /// The evidence of the guardian is missing.
    GuardianNeeded,
}

impl IdentityError {
    const fn registered(&self) -> Identity {
        match self {
            Self::SignInFailed => Identity::SIGN_IN_FAILED,
            Self::RefusedByCheck => Identity::REFUSED_BY_CHECK,
            Self::PinWait { .. } => Identity::PIN_WAIT,
            Self::PinLocked => Identity::PIN_LOCKED,
            Self::PinTooWeak => Identity::PIN_TOO_WEAK,
            Self::PinUsedBefore => Identity::PIN_USED_BEFORE,
            Self::EnvelopeInvalid => Identity::ENVELOPE_INVALID,
            Self::PinNotSet => Identity::PIN_NOT_SET,
            Self::PinWrong { attempts_left } => Identity::pin_wrong(*attempts_left),
            Self::PinNotAvailable { .. } => Identity::PIN_NOT_AVAILABLE,
            Self::BiometricsChanged => Identity::BIOMETRICS_CHANGED,
            Self::SmsCodeWrong => Identity::SMS_CODE_WRONG,
            Self::SmsCodeNotAccepted => Identity::SMS_CODE_NOT_ACCEPTED,
            Self::FaceCheckFailed => Identity::FACE_CHECK_FAILED,
            Self::PasskeyInvalid => Identity::PASSKEY_INVALID,
            Self::ProofInvalid => Identity::PROOF_INVALID,
            Self::PinEntriesDiffer => Identity::PIN_ENTRIES_DIFFER,
            Self::DeviceNotTrusted => Identity::DEVICE_NOT_TRUSTED,
            Self::DeviceLimit { .. } => Identity::DEVICE_LIMIT,
            Self::DeviceBlocked => Identity::DEVICE_BLOCKED,
            Self::TooManyPersons => Identity::TOO_MANY_PERSONS,
            Self::RequestDenied => Identity::REQUEST_DENIED,
            Self::RequestUnanswered => Identity::REQUEST_UNANSWERED,
            Self::MoreProofNeeded { .. } => Identity::MORE_PROOF_NEEDED,
            Self::SignedOut { .. } => Identity::SIGNED_OUT,
            Self::SessionLocked => Identity::SESSION_LOCKED,
            Self::ExternalSignInFailed => Identity::EXTERNAL_SIGN_IN_FAILED,
            Self::ExternalNotLinked => Identity::EXTERNAL_NOT_LINKED,
            Self::ApprovalUsed => Identity::APPROVAL_USED,
            Self::ApprovalExpired => Identity::APPROVAL_EXPIRED,
            Self::MethodNotAccepted { .. } => Identity::METHOD_NOT_ACCEPTED,
            Self::CoolingOff { .. } => Identity::COOLING_OFF,
            Self::UnderReview => Identity::UNDER_REVIEW,
            Self::PhoneChangeLimit => Identity::PHONE_CHANGE_LIMIT,
            Self::PayerCodeInvalid => Identity::PAYER_CODE_INVALID,
            Self::PayerCodeMismatch => Identity::PAYER_CODE_MISMATCH,
            Self::WebSignInFailed => Identity::WEB_SIGN_IN_FAILED,
            Self::RecoveryOpen { .. } => Identity::RECOVERY_OPEN,
            Self::RecoveryNotPossible => Identity::RECOVERY_NOT_POSSIBLE,
            Self::RecoveryWaiting { .. } => Identity::RECOVERY_WAITING,
            Self::SamePerson => Identity::SAME_PERSON,
            Self::PersonCodeInvalid => Identity::PERSON_CODE_INVALID,
            Self::AccessBlocked => Identity::ACCESS_BLOCKED,
            Self::PinInDialString => Identity::PIN_IN_DIAL_STRING,
            Self::GuardianNeeded => Identity::GUARDIAN_NEEDED,
        }
    }

    const fn class(&self) -> Class {
        match self {
            Self::PinTooWeak
            | Self::PinUsedBefore
            | Self::EnvelopeInvalid
            | Self::PinEntriesDiffer
            | Self::PersonCodeInvalid
            | Self::PinInDialString => Class::InvalidArgument,
            Self::SignInFailed
            | Self::PinWrong { .. }
            | Self::BiometricsChanged
            | Self::SmsCodeWrong
            | Self::FaceCheckFailed
            | Self::PasskeyInvalid
            | Self::ProofInvalid
            | Self::DeviceNotTrusted
            | Self::SignedOut { .. }
            | Self::SessionLocked
            | Self::WebSignInFailed => Class::Unauthenticated,
            Self::RefusedByCheck
            | Self::PinLocked
            | Self::DeviceBlocked
            | Self::RequestDenied
            | Self::SamePerson
            | Self::AccessBlocked => Class::PermissionDenied,
            Self::PayerCodeInvalid => Class::NotFound,
            Self::ApprovalUsed | Self::RecoveryOpen { .. } => Class::AlreadyExists,
            Self::PinNotSet
            | Self::SmsCodeNotAccepted
            | Self::DeviceLimit { .. }
            | Self::TooManyPersons
            | Self::RequestUnanswered
            | Self::MoreProofNeeded { .. }
            | Self::ExternalNotLinked
            | Self::ApprovalExpired
            | Self::MethodNotAccepted { .. }
            | Self::CoolingOff { .. }
            | Self::UnderReview
            | Self::PhoneChangeLimit
            | Self::PayerCodeMismatch
            | Self::RecoveryNotPossible
            | Self::RecoveryWaiting { .. }
            | Self::GuardianNeeded => Class::FailedPrecondition,
            Self::PinWait { .. } => Class::ResourceExhausted,
            Self::PinNotAvailable { .. } | Self::ExternalSignInFailed => Class::Unavailable,
        }
    }

    const fn retry(&self) -> Retry {
        match self {
            Self::RefusedByCheck
            | Self::PinLocked
            | Self::DeviceBlocked
            | Self::TooManyPersons
            | Self::RequestDenied
            | Self::ExternalNotLinked
            | Self::ApprovalUsed
            | Self::UnderReview
            | Self::PhoneChangeLimit
            | Self::RecoveryOpen { .. }
            | Self::RecoveryNotPossible
            | Self::SamePerson
            | Self::AccessBlocked
            | Self::RecoveryWaiting { after: None } => Retry::No,
            Self::PinWait { after }
            | Self::PinNotAvailable { after }
            | Self::CoolingOff { after }
            | Self::RecoveryWaiting { after: Some(after) } => Retry::After(*after),
            Self::SignInFailed
            | Self::PinTooWeak
            | Self::PinUsedBefore
            | Self::EnvelopeInvalid
            | Self::PinNotSet
            | Self::PinWrong { .. }
            | Self::BiometricsChanged
            | Self::SmsCodeWrong
            | Self::SmsCodeNotAccepted
            | Self::FaceCheckFailed
            | Self::PasskeyInvalid
            | Self::ProofInvalid
            | Self::PinEntriesDiffer
            | Self::DeviceNotTrusted
            | Self::DeviceLimit { .. }
            | Self::RequestUnanswered
            | Self::MoreProofNeeded { .. }
            | Self::SignedOut { .. }
            | Self::SessionLocked
            | Self::ExternalSignInFailed
            | Self::ApprovalExpired
            | Self::MethodNotAccepted { .. }
            | Self::PayerCodeInvalid
            | Self::PayerCodeMismatch
            | Self::WebSignInFailed
            | Self::PersonCodeInvalid
            | Self::PinInDialString
            | Self::GuardianNeeded => Retry::NewIntention,
        }
    }

    const fn next_step(&self) -> Option<&'static str> {
        match self {
            Self::PinLocked => Some("access/recovery_start"),
            Self::PinTooWeak | Self::PinUsedBefore | Self::PinNotSet | Self::PinEntriesDiffer => {
                Some("access/pin_choice")
            }
            Self::BiometricsChanged | Self::DeviceNotTrusted => Some("access/sign_in"),
            Self::SmsCodeWrong => Some("access/sms_code"),
            Self::FaceCheckFailed => Some("access/face_check"),
            Self::SmsCodeNotAccepted
            | Self::ProofInvalid
            | Self::RequestUnanswered
            | Self::MoreProofNeeded { .. } => Some("access/further_proof"),
            Self::DeviceLimit { .. } => Some("access/device_ready"),
            Self::SignedOut { .. } => Some("access/session_ended"),
            Self::SessionLocked => Some("access/app_lock"),
            Self::ExternalNotLinked => Some("access/start"),
            Self::RecoveryOpen { .. } | Self::RecoveryWaiting { .. } => {
                Some("access/recovery_state")
            }
            Self::PersonCodeInvalid => Some("access/in_person"),
            Self::AccessBlocked => Some("access/blocked"),
            Self::GuardianNeeded => Some("access/waiting_for_phone"),
            Self::SignInFailed
            | Self::RefusedByCheck
            | Self::PinWait { .. }
            | Self::EnvelopeInvalid
            | Self::PinWrong { .. }
            | Self::PinNotAvailable { .. }
            | Self::PasskeyInvalid
            | Self::DeviceBlocked
            | Self::TooManyPersons
            | Self::RequestDenied
            | Self::ExternalSignInFailed
            | Self::ApprovalUsed
            | Self::ApprovalExpired
            | Self::MethodNotAccepted { .. }
            | Self::CoolingOff { .. }
            | Self::UnderReview
            | Self::PhoneChangeLimit
            | Self::PayerCodeInvalid
            | Self::PayerCodeMismatch
            | Self::WebSignInFailed
            | Self::RecoveryNotPossible
            | Self::SamePerson
            | Self::PinInDialString => None,
        }
    }
}

impl ModuleError for IdentityError {
    type Code = Identity;

    fn statement(&self) -> Statement<Identity> {
        Statement {
            code: self.registered(),
            class: self.class(),
            retry: self.retry(),
            next_step: self.next_step(),
        }
    }
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code: Code = Registered::from(self.registered()).code();
        write!(f, "{code} {}", code.reason())
    }
}

impl fmt::Debug for IdentityError {
    /// Leaves out the values.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for IdentityError {}
