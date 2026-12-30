// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why the guard refuses, with the codes of the contract.

use core::fmt;

use proofs::Instant;

/// Why the guard refuses. No permit exists when it does. No variant says which check of a
/// signature or statement has failed; only the watch learns it.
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
    NotCovered,
    /// A cap is reached.
    CapReached {
        /// From when on it is possible again; nothing if it is not possible at any time.
        again: Option<Instant>,
    },
    /// The approval key is not in the register.
    KeyUnknown,
    /// Too many keys are new; this one stands in the waiting list.
    KeyWaiting {
        /// From when on the key can be used.
        again: Option<Instant>,
    },
    /// The payout account is not active yet.
    DestinationWaiting {
        /// From when on the account can be used.
        again: Option<Instant>,
    },
    /// The enrolment has no valid PIN proof for this key.
    EnrolmentInvalid,
    /// The policy is outside the hard bounds, or a signature is missing.
    PolicyRefused,
    /// The guard cannot decide now, and has given no permit.
    GuardUnavailable,
    /// A row of a register does not prove itself. An alarm; no permit is given while it is so.
    Unproven {
        /// The register.
        register: &'static str,
        /// The row.
        row: RowName,
    },
}

/// The name of a row of a register, as far as the alarm carries it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RowName([u8; 64]);

impl RowName {
    pub(crate) fn new(name: &str) -> Self {
        let mut kept = [0; 64];
        for (to, from) in kept.iter_mut().zip(name.bytes()) {
            *to = from;
        }
        Self(kept)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let bytes = self.0.split(|byte| *byte == 0).next().unwrap_or(&[]);
        core::str::from_utf8(bytes).unwrap_or("")
    }
}

impl fmt::Debug for RowName {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), out)
    }
}

impl GuardError {
    /// The code of the contract.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.names().0
    }

    /// The reason of the contract, which is stored with the refusal.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        self.names().1
    }

    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::InstructionInvalid => ("WLT-2650", "INSTRUCTION_INVALID"),
            Self::Stopped => ("WLT-2651", "STOPPED"),
            Self::ClassNotAllowed => ("WLT-2652", "CLASS_NOT_ALLOWED"),
            Self::EvidenceInvalid => ("WLT-2653", "EVIDENCE_INVALID"),
            Self::ContentDiffers => ("WLT-2654", "CONTENT_DIFFERS"),
            Self::AlreadyUsed => ("WLT-2655", "ALREADY_USED"),
            Self::NotOwner => ("WLT-2656", "NOT_OWNER"),
            Self::NotCovered => ("WLT-2657", "NOT_COVERED"),
            Self::CapReached { .. } => ("WLT-2658", "CAP_REACHED"),
            Self::KeyUnknown => ("WLT-2659", "KEY_UNKNOWN"),
            Self::KeyWaiting { .. } => ("WLT-2660", "KEY_WAITING"),
            Self::DestinationWaiting { .. } => ("WLT-2661", "DESTINATION_WAITING"),
            Self::EnrolmentInvalid => ("WLT-2662", "ENROLMENT_INVALID"),
            Self::PolicyRefused => ("WLT-2663", "POLICY_REFUSED"),
            Self::GuardUnavailable | Self::Unproven { .. } => ("WLT-2664", "GUARD_UNAVAILABLE"),
        }
    }

    /// From when on a new try can succeed, where the refusal says it.
    #[must_use]
    pub const fn again(self) -> Option<Instant> {
        match self {
            Self::CapReached { again }
            | Self::KeyWaiting { again }
            | Self::DestinationWaiting { again } => again,
            _ => None,
        }
    }

    /// Whether this refusal cannot occur in a healthy system and is a sign of a break-in.
    #[must_use]
    pub const fn is_alarm(self) -> bool {
        matches!(
            self,
            Self::EvidenceInvalid
                | Self::ContentDiffers
                | Self::AlreadyUsed
                | Self::NotOwner
                | Self::InstructionInvalid
                | Self::ClassNotAllowed
                | Self::Unproven { .. }
        )
    }

    /// The refusal that was stored under this reason.
    #[must_use]
    pub fn stored(reason: &str, again: Option<Instant>) -> Option<Self> {
        let all = [
            Self::InstructionInvalid,
            Self::Stopped,
            Self::ClassNotAllowed,
            Self::EvidenceInvalid,
            Self::ContentDiffers,
            Self::AlreadyUsed,
            Self::NotOwner,
            Self::NotCovered,
            Self::CapReached { again },
            Self::KeyUnknown,
            Self::KeyWaiting { again },
            Self::DestinationWaiting { again },
            Self::EnrolmentInvalid,
            Self::PolicyRefused,
        ];
        all.into_iter().find(|refusal| refusal.reason() == reason)
    }
}

impl fmt::Display for GuardError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (code, reason) = self.names();
        write!(out, "{code} {reason}")?;
        match self {
            Self::Unproven { register, row } => write!(out, " {register} {}", row.as_str()),
            _ => Ok(()),
        }
    }
}

impl core::error::Error for GuardError {}
