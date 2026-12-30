// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which proofs a checked confirmation has, and how two confirmations of one content make one
//! with two different proofs.

use super::{Method, Unspent};
use crate::Refusal;
use crate::content::acts::Act;
use crate::words::{Hash, PartyId};

/// A kind of proof that a check has found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProofKind {
    /// Finger or face, and the approval key of a phone has signed. The signature of the phone key
    /// beside a PIN is a condition of the PIN proof and no proof of its own.
    PhoneSignature,
    /// The PIN service has said that the PIN was right.
    PinProof,
    /// The PIN was typed over the operator's network (USSD), where the phone has no key. It comes
    /// with the PIN proof and never counts as a second proof.
    NetworkSign,
}

/// The one proof that one person has given with one confirmation.
#[derive(Clone)]
pub(super) struct Proof {
    person: PartyId,
    given: Given,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    /// With the approval key of this thumbprint, which stands for one phone.
    Signature(Hash),
    Pin,
    UssdPin,
}

impl Proof {
    pub(super) const fn new(person: PartyId, method: &Method<'_>) -> Self {
        let given = match method {
            Method::Signature { key, .. } => Given::Signature(*key),
            Method::Pin { .. } => Given::Pin,
            Method::UssdPin { .. } => Given::UssdPin,
        };
        Self { person, given }
    }

    pub(super) const fn person(&self) -> &PartyId {
        &self.person
    }

    fn has(&self, kind: ProofKind) -> bool {
        match kind {
            ProofKind::PhoneSignature => matches!(self.given, Given::Signature(_)),
            ProofKind::PinProof => matches!(self.given, Given::Pin | Given::UssdPin),
            ProofKind::NetworkSign => self.given == Given::UssdPin,
        }
    }

    /// Whether the two are different proofs: of two persons, of two kinds, or of two phones of one
    /// person. The PIN of one person is one proof, on whichever channel it was typed.
    fn differs_from(&self, other: &Self) -> bool {
        if self.person != other.person {
            return true;
        }
        match (self.given, other.given) {
            (Given::Signature(one), Given::Signature(two)) => one != two,
            (Given::Signature(_), _) | (_, Given::Signature(_)) => true,
            (Given::Pin | Given::UssdPin, Given::Pin | Given::UssdPin) => false,
        }
    }
}

/// The proofs of a checked confirmation: one, or two that were found to be different.
#[derive(Clone, Copy)]
pub struct Proofs<'a> {
    pub(super) first: &'a Proof,
    pub(super) second: Option<&'a Proof>,
}

impl<'a> Proofs<'a> {
    /// Whether one of the proofs is of this kind.
    #[must_use]
    pub fn has(self, kind: ProofKind) -> bool {
        self.first.has(kind) || self.second.is_some_and(|second| second.has(kind))
    }

    /// Whether there are two different proofs, as `approve+` asks. Kinds are never counted for
    /// this: it is true only after [`Unspent::with_second`].
    #[must_use]
    pub const fn two_different(self) -> bool {
        self.second.is_some()
    }

    /// The other person, where the second proof is of another one. Whether this person has the
    /// right to decide is for the receiver.
    #[must_use]
    pub fn second_person(self) -> Option<&'a PartyId> {
        self.second
            .map(|second| &second.person)
            .filter(|person| **person != self.first.person)
    }
}

impl<A: Act> Unspent<A> {
    /// Joins a second confirmation of the same content to this one, for `approve+`. Both must have
    /// passed their own check. The result is used once, like a single one.
    ///
    /// # Errors
    /// [`Refusal::Differs`] if the second content is another one. [`Refusal::Proof`] if it is the
    /// same proof again, if this one already has two, or if it is of another person and the
    /// content does not name in `for` the one for whom it is confirmed.
    pub fn with_second(mut self, second: Self) -> Result<Self, Refusal> {
        let (one, two) = (&self.0, &second.0);
        if one.content.write()? != two.content.write()? {
            return Err(Refusal::Differs);
        }
        let unnamed = one.proof.person != two.proof.person && one.content.for_party().is_none();
        if one.second.is_some()
            || two.second.is_some()
            || unnamed
            || !one.proof.differs_from(&two.proof)
        {
            return Err(Refusal::Proof);
        }
        self.0.second = Some(second.0.proof);
        Ok(self)
    }
}
