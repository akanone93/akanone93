// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken sample")]

//! The errors of the sign-in against the register.

use core::time::Duration;

use identity::IdentityError as E;
use kit_contract::Code as Word;
use kit_errors::codes::identity::Identity;
use kit_errors::{Class, Code, Failure, ModuleError, Retry, Value};
use kit_ids::ApprovalId;

const AFTER: Duration = Duration::from_secs(60);

fn word(text: &str) -> Word {
    Word::parse(text).unwrap()
}

fn every_error() -> Vec<E> {
    let recovery_id = ApprovalId::parse("apr_01m8qedc00e008000000000003").unwrap();
    vec![
        E::SignInFailed,
        E::RefusedByCheck,
        E::PinWait { after: AFTER },
        E::PinLocked,
        E::PinTooWeak,
        E::PinUsedBefore,
        E::EnvelopeInvalid,
        E::PinNotSet,
        E::PinWrong { attempts_left: 4 },
        E::PinNotAvailable { after: AFTER },
        E::BiometricsChanged,
        E::SmsCodeWrong,
        E::SmsCodeNotAccepted,
        E::FaceCheckFailed,
        E::PasskeyInvalid,
        E::ProofInvalid,
        E::PinEntriesDiffer,
        E::DeviceNotTrusted,
        E::DeviceLimit { device_ids: vec![] },
        E::DeviceBlocked,
        E::TooManyPersons,
        E::RequestDenied,
        E::RequestUnanswered,
        E::MoreProofNeeded {
            kinds: vec![word("pin")],
        },
        E::SignedOut {
            reason: word("staff"),
        },
        E::SessionLocked,
        E::ExternalSignInFailed,
        E::ExternalNotLinked,
        E::ApprovalUsed,
        E::ApprovalExpired,
        E::MethodNotAccepted {
            methods: vec![word("pin")],
        },
        E::CoolingOff { after: AFTER },
        E::UnderReview,
        E::PhoneChangeLimit,
        E::PayerCodeInvalid,
        E::PayerCodeMismatch,
        E::WebSignInFailed,
        E::RecoveryOpen {
            recovery_id,
            state: word("waiting"),
        },
        E::RecoveryNotPossible,
        E::RecoveryWaiting { after: Some(AFTER) },
        E::SamePerson,
        E::PersonCodeInvalid,
        E::AccessBlocked,
        E::PinInDialString,
        E::GuardianNeeded,
    ]
}

// Verifies: DLV-004, ARC-060.
#[test]
fn every_registered_code_has_one_error() {
    let codes: Vec<Code> = every_error()
        .into_iter()
        .map(|error| Failure::from(error).code())
        .collect();
    assert_eq!(codes, Identity::ALL);
}

// Verifies: ARC-031.
#[test]
fn a_waiting_time_is_told_to_the_caller() {
    for error in [
        E::PinWait { after: AFTER },
        E::PinNotAvailable { after: AFTER },
        E::CoolingOff { after: AFTER },
        E::RecoveryWaiting { after: Some(AFTER) },
    ] {
        assert_eq!(error.statement().retry, Retry::After(AFTER), "{error}");
    }
    let review = E::RecoveryWaiting { after: None };
    assert_eq!(review.statement().retry, Retry::No);
}

// Verifies: ARC-031.
#[test]
fn a_wrong_pin_names_the_attempts_left() {
    let failure = Failure::from(E::PinWrong { attempts_left: 4 });
    assert_eq!(failure.class(), Class::Unauthenticated);
    assert_eq!(failure.values(), [("attempts_left", Value::Count(4))]);
}
