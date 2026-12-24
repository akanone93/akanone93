// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a caller hands over. Nothing in it is believed.

use proofs::{Amount, Currency, Hash, InstructionId, MandateId, Name, ProofClass, Text};

/// How a person is said to have confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConfirmationMethod {
    /// With the approval key.
    Signature,
    /// With the PIN, and from the app the phone key.
    Pin,
}

/// The confirmation of one person (`contracts/proofs.md` §2.2 and §2.5).
#[derive(Clone)]
pub struct Confirmation {
    /// How the person has confirmed.
    pub method: ConfirmationMethod,
    /// The exact bytes that were confirmed.
    pub content: String,
    /// The exact bytes of release, language and lines.
    pub shown: String,
    /// The 32 bytes that tie the signature to cell and purpose.
    pub challenge: Hash,
    /// Signature over the signed bytes; none on USSD.
    pub signature: Option<[u8; 64]>,
    /// Thumbprint of the key that signed; none on USSD.
    pub key: Option<Hash>,
    /// The device, or the session on USSD.
    pub device: Text,
    /// Statement of the PIN service; only with the method `pin`.
    pub pin_proof: Option<String>,
    /// Full name of the payee; only on USSD, where the content masks it.
    pub to_name: Option<Name>,
}

/// The signature of one person of the staff with a security key (§4).
#[derive(Clone)]
pub struct StaffSignature {
    /// The exact content that was signed.
    pub content: String,
    /// The 32 bytes of the ceremony.
    pub nonce: [u8; 32],
    /// The credential that signed.
    pub credential: Vec<u8>,
    /// What the authenticator says.
    pub authenticator_data: Vec<u8>,
    /// What the browser says, with the web origin.
    pub client_data_json: Vec<u8>,
    /// The signature in the form of WebAuthn.
    pub signature: Vec<u8>,
}

/// One item of a container or list, with its path to the root (§5).
#[derive(Clone)]
pub struct Item {
    /// Number of the item, beginning with 1.
    pub n: u32,
    /// Amount.
    pub amount: Amount,
    /// Currency.
    pub currency: Currency,
    /// Destination in its machine form.
    pub to: Text,
    /// Name of the receiver.
    pub name: Name,
    /// The random bytes of the item.
    pub salt: [u8; 16],
    /// The hashes from the item to the root.
    pub path: Vec<Hash>,
}

/// Evidence of one class. The class `rule` has none of its own.
#[derive(Clone)]
pub enum Evidence {
    /// Of the class `person`: one confirmation.
    Person(Vec<Confirmation>),
    /// Of the class `company`.
    Company {
        /// One confirmation of each approver; empty where software pays.
        confirmations: Vec<Confirmation>,
        /// Statement of the software of the company.
        software: Option<String>,
        /// The item, where a container was approved.
        item: Option<Item>,
    },
    /// Of the class `mandate`.
    Mandate {
        /// The mandate.
        id: MandateId,
        /// Number of this execution, beginning with 1.
        execution: u32,
    },
    /// Of the class `code`.
    Code {
        /// Confirmation that made the payer code.
        code: Box<Confirmation>,
        /// Confirmation of the agent who hands over cash.
        hand_over: Option<Box<Confirmation>>,
    },
    /// Of the class `card`: statement of the card connector.
    Card(String),
    /// Of the class `debit`: statement of the network.
    Debit(String),
    /// Of the class `origin`: inbound statement of the original payment.
    Origin(String),
    /// Of the class `staff`.
    Staff {
        /// Signatures of different persons; the first is that of the one who prepared.
        signatures: Vec<StaffSignature>,
        /// The item, where a list was signed.
        item: Option<Item>,
    },
    /// Of the class `inbound`: inbound statement for this money.
    Inbound(String),
}

impl Evidence {
    /// The class that it belongs to.
    pub(crate) const fn class(&self) -> ProofClass {
        match self {
            Self::Person(_) => ProofClass::Person,
            Self::Company { .. } => ProofClass::Company,
            Self::Mandate { .. } => ProofClass::Mandate,
            Self::Code { .. } => ProofClass::Code,
            Self::Card(_) => ProofClass::Card,
            Self::Debit(_) => ProofClass::Debit,
            Self::Origin(_) => ProofClass::Origin,
            Self::Staff { .. } => ProofClass::Staff,
            Self::Inbound(_) => ProofClass::Inbound,
        }
    }

    /// Every confirmation in it.
    pub(crate) fn confirmations(&self) -> Vec<&Confirmation> {
        match self {
            Self::Person(confirmations) | Self::Company { confirmations, .. } => {
                confirmations.iter().collect()
            }
            Self::Code { code, hand_over } => {
                let agent = hand_over.iter().map(AsRef::as_ref);
                core::iter::once(code.as_ref()).chain(agent).collect()
            }
            Self::Mandate { .. }
            | Self::Card(_)
            | Self::Debit(_)
            | Self::Origin(_)
            | Self::Staff { .. }
            | Self::Inbound(_) => Vec::new(),
        }
    }
}

/// Proof that an earlier attempt of the same movement can no longer be executed.
#[derive(Clone)]
pub struct EndedAttempt {
    /// Statement of the connector with the result `not_executed`.
    pub outcome_statement: String,
    /// Statement of the gate, which must not contradict it.
    pub gate_statement: String,
}

/// One instruction with everything that travels beside it.
#[derive(Clone)]
pub struct PermitRequest {
    /// The signed instruction of the engine.
    pub instruction: String,
    /// The evidence, one entry for each class; empty for a rule below the step of the guard.
    pub evidence: Vec<Evidence>,
    /// Payee statement of the connector; none if no name was checked.
    pub payee_statement: Option<String>,
    /// Hold statement of the bank's system; only in connected mode.
    pub hold_statement: Option<String>,
    /// Proof for the attempt before; none for the first one.
    pub ended_attempt: Option<EndedAttempt>,
}

/// The permit as it was given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PermitAnswer {
    /// Its ID, `prm_…`.
    pub permit_id: String,
    /// The signed statement.
    pub permit: String,
    /// The instruction that it is for.
    pub instruction_id: InstructionId,
}
