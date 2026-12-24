// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calls of the contract with their answers. Nothing in a call is believed before it was
//! checked.

use std::time::Duration;

use proofs::{ApprovalId, Hash, Instant, PartyId, PinPurpose, PinWay, Text};

use crate::rules::weak::Personal;
use crate::staff::StaffEvidence;

/// The key under which a call may be repeated: a UUID in its small form.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CallKey(String);

impl CallKey {
    /// Refuses every other form.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let groups: Vec<usize> = text.split('-').map(str::len).collect();
        let small = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f' | b'-');
        (groups == [8, 4, 4, 4, 12] && text.bytes().all(small)).then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an envelope was made.
#[derive(Clone)]
pub enum Maker {
    /// In the app.
    Phone {
        /// The device.
        device: Text,
        /// Thumbprint of its phone key, which stands in the envelope.
        phone_key: Hash,
    },
    /// On the line of an operator.
    Ussd {
        /// The statement `wallet-ussd-input` of the kind `secret` over this envelope.
        input: String,
    },
}

/// A sealed PIN with what the person saw.
#[derive(Clone)]
pub struct Entry {
    /// Where it was made.
    pub maker: Maker,
    /// The envelope.
    pub envelope: Vec<u8>,
    /// The exact bytes of the content that was confirmed.
    pub content: Vec<u8>,
    /// The exact bytes of release, language and lines that were shown.
    pub shown: Vec<u8>,
}

/// A signature of a phone over the content of the case.
#[derive(Clone)]
pub struct PhoneEvidence {
    /// The public key as an uncompressed point. Only its thumbprint says whose it is.
    pub public: [u8; 65],
    /// The exact bytes of what this phone has shown.
    pub shown: Vec<u8>,
    /// ES256 over the signed bytes.
    pub signature: [u8; 64],
}

/// A proof beside the PIN, or in place of it. A PIN proof is none of them: the PIN of a set is
/// the envelope of the same call.
#[derive(Clone)]
pub enum GivenProof {
    /// The phone from which the envelope came.
    OwnPhone(PhoneEvidence),
    /// Another phone of the person.
    OldPhone(PhoneEvidence),
    /// Members of staff before whom the person stood.
    Branch(Vec<StaffEvidence>),
    /// A confirmer before whom the person stood.
    Agent(Vec<u8>),
    /// The statement of a connector program about the old sign-in.
    Linked(String),
    /// The statement of a connector program about a face check.
    Face(String),
    /// A code or the number of the operator: only the word of the caller.
    Number,
    /// The waiting time of the recovery that the call names.
    Wait,
    /// Members of staff in the review.
    Review(Vec<StaffEvidence>),
    /// A phone of the guardian of a child.
    Guardian(PhoneEvidence),
}

/// Asks for a one-time number.
#[derive(Clone)]
pub struct GetNumber {
    /// The person, where somebody knows it.
    pub party: Option<PartyId>,
    /// What the PIN is asked for.
    pub purpose: PinPurpose,
    /// Hash of the bytes that the PIN confirms.
    pub signed_hash: Hash,
}

/// A one-time number.
#[derive(Clone)]
pub struct Number {
    /// The number.
    pub number: [u8; 32],
    /// From when on it is refused.
    pub expires_at: Instant,
    /// The document with the public key for envelopes, signed by the root key of the cell.
    pub public_key: Vec<u8>,
}

/// Asks whether a PIN is right.
#[derive(Clone)]
pub struct CheckPin {
    /// The person.
    pub party: PartyId,
    /// What the PIN is asked for.
    pub purpose: PinPurpose,
    /// The entry.
    pub entry: Entry,
    /// The recovery to which the proofs belong.
    pub approval: Option<ApprovalId>,
    /// The other proofs of a set, for the content `phone_add`.
    pub proofs: Vec<GivenProof>,
}

/// Asks for a new PIN.
#[derive(Clone)]
pub struct SetPin {
    /// The person.
    pub party: PartyId,
    /// The first entry of the new PIN.
    pub first: Entry,
    /// The second one; it can confirm a phone.
    pub second: Entry,
    /// The present PIN, only for a change.
    pub present: Option<Entry>,
    /// The recovery to which the proofs belong.
    pub approval: Option<ApprovalId>,
    /// The proofs of a set.
    pub proofs: Vec<GivenProof>,
    /// What a PIN may not show. It is not part of the stored call.
    pub personal: Personal,
}

/// A new PIN was set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PinSet {
    /// When.
    pub set_at: Instant,
    /// How.
    pub way: PinWay,
    /// The statement `wallet-pin-proof`, where the second entry confirmed a phone.
    pub proof: Option<String>,
}

/// The state of a PIN.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinState {
    /// There was never one.
    NotSet,
    /// It can be used.
    Active,
    /// A waiting time runs.
    Waiting,
    /// Only a recovery helps.
    Locked,
    /// It ended with the access.
    Ended,
}

/// The state of a PIN without any secret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StateOfPin {
    /// The state.
    pub state: PinState,
    /// Attempts left until the lock.
    pub attempts_left: Option<u32>,
    /// End of a waiting time.
    pub wait_until: Option<Instant>,
    /// When the present PIN was set, and how.
    pub set: Option<(Instant, PinWay)>,
}

/// A signed list of which the service keeps a copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    /// Keys of the staff.
    StaffKey,
    /// Agents who may confirm persons.
    Confirmer,
    /// Keys of connector programs.
    ConnectorKey,
    /// Stop orders of the watch.
    Stop,
    /// Settings of the PIN.
    Setting,
    /// The list of a key ceremony, which brings the first staff keys.
    StaffKeyList,
}

/// What an entry does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListChange {
    /// It adds.
    Add,
    /// It ends for good.
    End,
}

/// One entry of a signed list.
#[derive(Clone)]
pub struct ListEntry {
    /// The list.
    pub list: List,
    /// What it does.
    pub change: ListChange,
    /// The exact bytes of the entry; for a stop order the statement of the watch.
    pub content: Vec<u8>,
    /// The signatures of the staff, that of the person who has prepared it first.
    pub signatures: Vec<StaffEvidence>,
    /// For the list of a key ceremony the statement of the second custodian; `content` is that of
    /// the first. Empty for every other list.
    pub co_signed: Vec<u8>,
}

/// How long the answer of a call is kept for a repeat, in milliseconds.
pub(crate) const KEPT: u64 = 7 * 24 * 3_600_000;

/// How long a call waits for its turn at the slow comparison.
pub(crate) const TURN: Duration = Duration::from_secs(5);

/// Joins the parts of a call so that no two different calls give the same bytes.
#[derive(Default)]
struct Parts(Vec<u8>);

impl Parts {
    fn add(&mut self, part: &[u8]) {
        let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
        self.0.extend_from_slice(&length.to_be_bytes());
        self.0.extend_from_slice(part);
    }

    fn word(&mut self, word: &impl proofs::Word) {
        self.add(word.write().as_bytes());
    }

    fn entry(&mut self, entry: &Entry) {
        match &entry.maker {
            Maker::Phone { device, phone_key } => {
                self.add(b"phone");
                self.word(device);
                self.word(phone_key);
            }
            Maker::Ussd { input } => {
                self.add(b"ussd");
                self.add(input.as_bytes());
            }
        }
        self.add(&entry.envelope);
        self.add(&entry.content);
        self.add(&entry.shown);
    }

    fn phone(&mut self, name: &[u8], evidence: &PhoneEvidence) {
        self.add(name);
        self.add(&evidence.public);
        self.add(&evidence.shown);
        self.add(&evidence.signature);
    }

    fn staff(&mut self, name: &[u8], signatures: &[StaffEvidence]) {
        self.add(name);
        self.add(&signatures.len().to_be_bytes());
        for signature in signatures {
            self.add(&signature.content);
            self.add(&signature.nonce);
            self.word(&signature.credential);
            self.add(&signature.authenticator_data);
            self.add(&signature.client_data_json);
            self.add(&signature.signature);
        }
    }

    fn proofs(&mut self, approval: Option<&ApprovalId>, proofs: &[GivenProof]) {
        self.add(
            approval
                .map_or_else(String::new, proofs::Word::write)
                .as_bytes(),
        );
        for proof in proofs {
            match proof {
                GivenProof::OwnPhone(evidence) => self.phone(b"own_phone", evidence),
                GivenProof::OldPhone(evidence) => self.phone(b"old_phone", evidence),
                GivenProof::Guardian(evidence) => self.phone(b"guardian", evidence),
                GivenProof::Branch(signatures) => self.staff(b"branch", signatures),
                GivenProof::Review(signatures) => self.staff(b"review", signatures),
                GivenProof::Agent(evidence) => {
                    self.add(b"agent");
                    self.add(evidence);
                }
                GivenProof::Linked(statement) => {
                    self.add(b"linked");
                    self.add(statement.as_bytes());
                }
                GivenProof::Face(statement) => {
                    self.add(b"face");
                    self.add(statement.as_bytes());
                }
                GivenProof::Number => self.add(b"number"),
                GivenProof::Wait => self.add(b"wait"),
            }
        }
    }
}

impl CheckPin {
    /// Hash of the complete call, by which a repeat is known.
    pub(crate) fn hash(&self) -> Hash {
        let mut parts = Parts::default();
        parts.word(&self.party);
        parts.word(&self.purpose);
        parts.entry(&self.entry);
        parts.proofs(self.approval.as_ref(), &self.proofs);
        Hash::of(&parts.0)
    }
}

impl SetPin {
    /// Hash of the call without the personal values, which leave no trace.
    pub(crate) fn hash(&self) -> Hash {
        let mut parts = Parts::default();
        parts.word(&self.party);
        parts.entry(&self.first);
        parts.entry(&self.second);
        match &self.present {
            Some(present) => parts.entry(present),
            None => parts.add(b"none"),
        }
        parts.proofs(self.approval.as_ref(), &self.proofs);
        Hash::of(&parts.0)
    }
}
