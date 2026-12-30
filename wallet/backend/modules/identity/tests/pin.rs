// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The errors of the PIN service against those of the sign-in, which hands them on.

use core::time::Duration;

use identity::IdentityError as I;
use kit_errors::ModuleError;
use pin::PinError as P;

const AFTER: Duration = Duration::from_secs(60);

// Verifies: ARC-031, DLV-004.
#[test]
fn both_programs_say_the_same_about_an_error() {
    let after = AFTER;
    let attempts_left = 4;
    let pairs = [
        (P::Wait { after }, I::PinWait { after }),
        (P::Locked, I::PinLocked),
        (P::TooWeak, I::PinTooWeak),
        (P::UsedBefore, I::PinUsedBefore),
        (P::EnvelopeInvalid, I::EnvelopeInvalid),
        (P::NotSet, I::PinNotSet),
        (P::Wrong { attempts_left }, I::PinWrong { attempts_left }),
        (P::NotAvailable { after }, I::PinNotAvailable { after }),
        (P::ProofInvalid, I::ProofInvalid),
        (P::EntriesDiffer, I::PinEntriesDiffer),
        (
            P::RecoveryWaiting { after },
            I::RecoveryWaiting { after: Some(after) },
        ),
        (P::GuardianNeeded, I::GuardianNeeded),
    ];
    for (pin, identity) in pairs {
        let (one, other) = (pin.statement(), identity.statement());
        assert_eq!(pin.to_string(), identity.to_string());
        assert_eq!(one.class, other.class, "{pin}");
        assert_eq!(one.retry, other.retry, "{pin}");
        assert_eq!(one.next_step, other.next_step, "{pin}");
    }
}
