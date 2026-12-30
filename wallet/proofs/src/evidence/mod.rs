// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The evidence that a person has confirmed a content, and its check.
//!
//! Each part that acts on a confirmation checks it itself, in the order of the contract: the
//! content against the facts, the release against its own list, then signature and PIN proof
//! against the enrolment of the person. The result is [`Approved`], which nothing else can make.

pub(crate) mod keys;
pub(crate) mod proofs;
pub(crate) mod sent;
pub(crate) mod shown;

use alloc::vec::Vec;
use core::fmt;

use crate::content::acts::Act;
use crate::content::reference::Reference;
use crate::content::{Binding, Content, content};
use crate::kinds::person::{PinChannel, PinProof, PinPurpose};
use crate::register::{RegisterEntry, Usage};
use crate::statement::{Checked, Statement};
use crate::words::{CellId, Hash, PartyId, Text, Word as _};
use crate::{Channel, Instant, Refusal};
use keys::{Enrolled, PersonKey};
use proofs::{Proof, Proofs};
use shown::{Releases, Shown};

/// The bytes that the key of a phone signs: three hashes of 32 bytes. They tie the signature to
/// one cell, one content and what was shown.
#[derive(Clone, PartialEq, Eq)]
pub struct SignedBytes {
    challenge: Hash,
    bytes: Vec<u8>,
}

impl SignedBytes {
    /// Computes them from the exact bytes of the content and of what was shown.
    #[must_use]
    pub fn new(cell: &CellId, content: &[u8], shown: &[u8]) -> Self {
        let cell = cell.write();
        let parts = [b"wallet person 1\0", cell.as_bytes(), b"\0", content];
        let challenge = Hash::of(&parts.concat());
        let hashes = [challenge, Hash::of(content), Hash::of(shown)];
        Self {
            challenge,
            bytes: hashes.map(|hash| *hash.as_bytes()).concat(),
        }
    }

    /// The first of the three hashes, which holds purpose, cell and content.
    #[must_use]
    pub const fn challenge(&self) -> Hash {
        self.challenge
    }

    /// The 96 bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Their hash, which a PIN proof names in `sh`.
    #[must_use]
    pub fn hash(&self) -> Hash {
        Hash::of(&self.bytes)
    }
}

/// How a person has confirmed. An approval with a PIN from the app without the signature of the
/// phone key does not exist here.
#[derive(Clone, Copy)]
pub enum Method<'a> {
    /// `signature`: finger or face, and the approval key has signed.
    Signature {
        /// Thumbprint of the key that is said to have signed.
        key: Hash,
        /// ES256 over the signed bytes.
        signature: &'a [u8; 64],
    },
    /// `pin` in the app: the PIN, and the phone key has signed.
    Pin {
        /// Thumbprint of the key that is said to have signed.
        key: Hash,
        /// ES256 over the signed bytes.
        signature: &'a [u8; 64],
        /// The word of the PIN service.
        proof: &'a Statement<Checked<PinProof>>,
    },
    /// `pin` on USSD, where the phone has no key.
    UssdPin {
        /// The word of the PIN service.
        proof: &'a Statement<Checked<PinProof>>,
    },
}

/// The evidence of a confirmation as it was received. Nothing in it is believed.
#[derive(Clone, Copy)]
pub struct Evidence<'a> {
    /// The exact bytes that were confirmed.
    pub content: &'a [u8],
    /// The exact bytes of what was shown.
    pub shown: &'a [u8],
    /// The challenge that the phone or gateway has computed. It is computed again.
    pub challenge: Hash,
    /// The device, or the session on USSD.
    pub device: &'a Text,
    /// How the person has confirmed.
    pub method: Method<'a>,
}

/// What the checking part knows itself.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    /// Its own cell.
    pub cell: &'a CellId,
    /// The person whose word is needed, with the keys of the enrolment.
    pub person: &'a Enrolled,
    /// Its own copy of the approved releases.
    pub releases: &'a Releases,
    /// The present time.
    pub now: Instant,
}

impl Evidence<'_> {
    /// Checks everything except whether the confirmation was used before. `facts` and `binding`
    /// are what the checking part is about to act on, never something read from the evidence.
    ///
    /// # Errors
    /// The first check that was not passed: [`Refusal::Differs`] for another content,
    /// [`Refusal::Time`] after its end, [`Refusal::Release`], [`Refusal::Key`],
    /// [`Refusal::Signature`], and [`Refusal::Proof`] for a PIN proof that is not for this.
    pub fn verify<A: Act>(
        &self,
        facts: A,
        binding: &Binding,
        known: &Known<'_>,
    ) -> Result<Unspent<A>, Refusal> {
        let channel = match self.method {
            Method::Signature { .. } | Method::Pin { .. } => Channel::App,
            Method::UssdPin { .. } => Channel::Ussd,
        };
        let content = content(&facts, binding, channel)?;
        content.compare(self.content)?;
        if known.now >= binding.until {
            return Err(Refusal::Time);
        }
        let shown = Shown::read(self.shown)?;
        if !known.releases.allow(&shown) {
            return Err(Refusal::Release);
        }
        let signed = SignedBytes::new(known.cell, self.content, self.shown);
        if signed.challenge() != self.challenge {
            return Err(Refusal::Signature);
        }
        let person = known.person;
        let purpose = content.act().purpose();
        match self.method {
            Method::Signature { key, signature } => {
                if purpose == PinPurpose::Change || facts.signer().is_some() {
                    return Err(Refusal::Proof);
                }
                signed_by(person.approval_key.as_ref(), key, &signed, signature)?;
            }
            Method::Pin {
                key,
                signature,
                proof,
            } => {
                if facts.signer().is_some_and(|only| only != key) {
                    return Err(Refusal::Key);
                }
                signed_by(person.phone_key.as_ref(), key, &signed, signature)?;
                self.has_pin(proof, PinChannel::App, purpose, &signed, known)?;
            }
            Method::UssdPin { proof } => {
                self.has_pin(proof, PinChannel::Ussd, purpose, &signed, known)?;
            }
        }
        Ok(Unspent(Approved {
            facts,
            content,
            shown,
            proof: Proof::new(person.person.clone(), &self.method),
            second: None,
            signed_hash: signed.hash(),
        }))
    }

    /// Whether the PIN proof is for this person, purpose, channel, device and these bytes.
    fn has_pin(
        &self,
        proof: &Statement<Checked<PinProof>>,
        channel: PinChannel,
        purpose: PinPurpose,
        signed: &SignedBytes,
        known: &Known<'_>,
    ) -> Result<(), Refusal> {
        let pin = proof.body();
        let fits = proof.common().cell == *known.cell
            && pin.subject == known.person.person
            && pin.purpose == purpose
            && pin.channel == channel
            && pin.device == *self.device
            && pin.signed_hash == signed.hash();
        if fits { Ok(()) } else { Err(Refusal::Proof) }
    }
}

fn signed_by(
    enrolled: Option<&PersonKey>,
    named: Hash,
    signed: &SignedBytes,
    signature: &[u8; 64],
) -> Result<(), Refusal> {
    enrolled
        .filter(|key| key.thumbprint() == named)
        .ok_or(Refusal::Key)?
        .verify(signed.as_bytes(), signature)
}

/// A confirmation that passed every check except the last: whether it was used before. It cannot
/// be copied, and its facts cannot be read.
pub struct Unspent<A>(Approved<A>);

impl<A: Act> Unspent<A> {
    /// What the receiver enters into its register of used confirmations, in the transaction of
    /// the first use.
    pub fn entry(&self) -> RegisterEntry<Reference> {
        let Binding { reference, until } = self.0.content.binding();
        RegisterEntry::new(reference.clone(), self.0.signed_hash, *until)
    }

    /// The last check. `usage` is what the register has said about [`Unspent::entry`].
    ///
    /// # Errors
    /// [`Refusal::Repeated`] if the reference was used before, whatever was confirmed with it then,
    /// for a person can confirm the same thing twice, for example in two languages.
    /// [`Refusal::Unsure`] without a clear answer or with that of another confirmation.
    pub fn use_once(self, usage: Usage<Reference>) -> Result<Approved<A>, Refusal> {
        let reference = &self.0.content.binding().reference;
        match usage.first(reference, self.0.signed_hash) {
            Ok(()) => Ok(self.0),
            Err(Refusal::Conflict) => Err(Refusal::Repeated),
            Err(refusal) => Err(refusal),
        }
    }
}

/// The facts of an act that a person has confirmed. It exists only after every check of
/// [`Evidence::verify`] and [`Unspent::use_once`], and it cannot be copied.
pub struct Approved<A> {
    facts: A,
    content: Content,
    shown: Shown,
    proof: Proof,
    second: Option<Proof>,
    signed_hash: Hash,
}

impl<A: Act> Approved<A> {
    /// The facts, exactly as they were compared.
    #[must_use]
    pub const fn facts(&self) -> &A {
        &self.facts
    }

    /// Who has confirmed; with two proofs, who has given the first.
    #[must_use]
    pub const fn person(&self) -> &PartyId {
        self.proof.person()
    }

    /// Which kinds of proof were checked, and whether there are two different ones.
    #[must_use]
    pub const fn proofs(&self) -> Proofs<'_> {
        Proofs {
            first: &self.proof,
            second: self.second.as_ref(),
        }
    }

    /// The content that was confirmed.
    #[must_use]
    pub const fn content(&self) -> &Content {
        &self.content
    }

    /// Release, language and lines, to be stored with the evidence.
    #[must_use]
    pub const fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The hash of the signed bytes.
    #[must_use]
    pub const fn signed_hash(&self) -> Hash {
        self.signed_hash
    }
}

/// Prints nothing of the person.
impl<A> fmt::Debug for Unspent<A> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Unspent(..)")
    }
}

/// Prints nothing of the person.
impl<A> fmt::Debug for Approved<A> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Approved(..)")
    }
}
