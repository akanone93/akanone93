// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Evidence as a phone, a PIN service and a gateway would make it.

use proofs::{
    Act, Approved, Binding, CellId, Channel, Checked, Enrolled, Evidence, Hash, Known, Method,
    PersonKey, PinChannel, PinProof, PinPurpose, Refusal, Release, Releases, Shown, SignedBytes,
    Statement, Text, Usage, content,
};

use super::person::{PERSON, pin_proof};
use super::{CELL, ED25519, MADE, OTHER_P256, P256, TestKey, common_of, expected, unhex, w};

pub const RELEASE: &str = "sha256:release-7";

pub fn shown() -> Shown {
    Shown {
        release: w(RELEASE),
        language: w("am"),
        lines: Hash::of(b"the lines as shown"),
    }
}

pub fn person_key(key: &TestKey) -> PersonKey {
    PersonKey::new(&unhex(key.public)).unwrap()
}

/// The person with the phone key [`P256`] and the approval key [`OTHER_P256`].
pub fn enrolled() -> Enrolled {
    Enrolled {
        person: w(PERSON),
        phone_key: Some(person_key(&P256)),
        approval_key: Some(person_key(&OTHER_P256)),
    }
}

pub fn releases() -> Releases {
    let release = Release {
        digest: w(RELEASE),
        languages: vec![w("en"), w("am")],
    };
    Releases::new(vec![release]).unwrap()
}

/// A statement of the PIN service that a receiver has checked.
pub fn checked_pin(proof: &PinProof) -> Statement<Checked<PinProof>> {
    let cell = w(CELL);
    ED25519
        .make(&common_of("pin-1", proof), proof)
        .check(&expected(&cell), &ED25519.keys::<PinProof>(), |_| {
            Usage::First
        })
        .unwrap()
}

/// One confirmation, whose parts a test can change before it is checked.
#[derive(Clone)]
pub struct Sample {
    pub content: String,
    pub shown: String,
    pub cell: CellId,
    pub device: Text,
    pub key: Hash,
    pub signature: [u8; 64],
    pub pin: PinProof,
}

impl Sample {
    pub fn signed(&self) -> SignedBytes {
        SignedBytes::new(&self.cell, self.content.as_bytes(), self.shown.as_bytes())
    }

    /// Signs what stands here now.
    pub fn sign(mut self, key: &TestKey) -> Self {
        let signed = self.signed();
        self.key = person_key(key).thumbprint();
        self.signature = key.sign(signed.as_bytes());
        self.pin.signed_hash = signed.hash();
        self
    }

    pub fn new<A: Act>(facts: &A, binding: &Binding, channel: Channel) -> Self {
        let content = content(facts, binding, channel).unwrap();
        let pin_channel = if channel == Channel::Ussd {
            PinChannel::Ussd
        } else {
            PinChannel::App
        };
        let sample = Self {
            content: content.write().unwrap(),
            shown: shown().write().unwrap(),
            cell: w(CELL),
            device: w("device-1"),
            key: Hash::of(b""),
            signature: [0; 64],
            pin: PinProof {
                purpose: content.act().purpose(),
                channel: pin_channel,
                ..pin_proof()
            },
        };
        sample.sign(&P256)
    }

    /// The check of a receiver that has seen nothing before.
    pub fn check<A: Act>(
        &self,
        way: Way,
        facts: A,
        binding: &Binding,
        known: &Known<'_>,
    ) -> Result<Approved<A>, Refusal> {
        let proof = checked_pin(&self.pin);
        let (key, signature) = (self.key, &self.signature);
        let method = match way {
            Way::Signature => Method::Signature { key, signature },
            Way::Pin => Method::Pin {
                key,
                signature,
                proof: &proof,
            },
            Way::Ussd => Method::UssdPin { proof: &proof },
        };
        let evidence = Evidence {
            content: self.content.as_bytes(),
            shown: self.shown.as_bytes(),
            challenge: self.signed().challenge(),
            device: &self.device,
            method,
        };
        evidence
            .verify(facts, binding, known)?
            .use_once(Usage::First)
    }
}

/// How a sample is confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Signature,
    Pin,
    Ussd,
}

/// Everything that a receiver knows itself.
pub struct Receiver {
    pub cell: CellId,
    pub person: Enrolled,
    pub releases: Releases,
    pub now: proofs::Instant,
}

impl Receiver {
    pub fn new() -> Self {
        Self {
            cell: w(CELL),
            person: enrolled(),
            releases: releases(),
            now: w(MADE),
        }
    }

    pub fn known(&self) -> Known<'_> {
        Known {
            cell: &self.cell,
            person: &self.person,
            releases: &self.releases,
            now: self.now,
        }
    }
}

/// Every purpose of a PIN.
pub const PURPOSES: [PinPurpose; 4] = [
    PinPurpose::Approve,
    PinPurpose::Change,
    PinPurpose::SignIn,
    PinPurpose::View,
];
