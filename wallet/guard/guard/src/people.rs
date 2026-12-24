// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of what a person has confirmed, with the keys of the guard's own register.

use std::collections::BTreeMap;

use proofs::{
    Act, Approved, Content, Enrolled, Hash, Instant, Known, Method, PartyId, PersonKey, PinProof,
    PinWay, Reference, Refusal, Releases, Word as _,
};

use crate::home::Desk;
use crate::refusal::GuardError;
use crate::request::{Confirmation, ConfirmationMethod};

/// Which of the two keys of a phone it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyKind {
    /// Signs only after finger or face.
    Approval,
    /// Proves the phone beside a PIN.
    Phone,
}

/// A key of the register, as it stands at this moment.
#[derive(Clone)]
pub struct RegisteredKey {
    /// Whose key it is.
    pub party: PartyId,
    /// Approval or phone key.
    pub kind: KeyKind,
    /// The public key.
    pub key: PersonKey,
    /// When it was added.
    pub added_at: Instant,
    /// It may no longer be used.
    pub ended: bool,
    /// It stands in the waiting list of too many new keys.
    pub waiting: bool,
}

/// The keys that the evidence names and the register knows, by their thumbprints.
pub type KnownKeys = BTreeMap<String, RegisteredKey>;

/// What one confirmation has proven.
pub(crate) struct Proven {
    pub(crate) person: PartyId,
    pub(crate) reference: Reference,
    pub(crate) hash: Hash,
    pub(crate) key: Option<Hash>,
    /// Without a key of a phone: the PIN was typed on the line of an operator.
    pub(crate) ussd: bool,
    /// When the PIN was set by recovery, as the PIN service says it in its proof.
    pub(crate) recovered_at: Option<Instant>,
}

/// Which person must have confirmed.
#[derive(Clone, Copy)]
pub(crate) enum Who<'a> {
    /// This one.
    Only(&'a PartyId),
    /// Anyone whom the register knows by the key. The caller judges who it is.
    Known,
}

/// The registers that every confirmation is checked with.
#[derive(Clone, Copy)]
pub(crate) struct Register<'a> {
    pub(crate) keys: &'a KnownKeys,
    pub(crate) releases: &'a Releases,
}

/// The content as it was confirmed, to take from it what the instruction does not say.
pub(crate) fn read(confirmation: &Confirmation) -> Result<Content, GuardError> {
    Content::read(confirmation.content.as_bytes()).map_err(|_| GuardError::EvidenceInvalid)
}

/// The keys with which this confirmation may be signed: the one it names, if the register has it
/// for the person and for this method.
fn enrolled(
    confirmation: &Confirmation,
    who: Who<'_>,
    keys: &KnownKeys,
) -> Result<Enrolled, GuardError> {
    let Some(named) = confirmation.key else {
        // On USSD there is no key. Then only the person who must confirm can be meant.
        let Who::Only(person) = who else {
            return Err(GuardError::EvidenceInvalid);
        };
        return Ok(Enrolled {
            person: person.clone(),
            phone_key: None,
            approval_key: None,
        });
    };
    let known = keys.get(&named.write()).ok_or(GuardError::KeyUnknown)?;
    let kind = match confirmation.method {
        ConfirmationMethod::Signature => KeyKind::Approval,
        ConfirmationMethod::Pin => KeyKind::Phone,
    };
    let right = match who {
        Who::Only(person) => known.party == *person,
        Who::Known => true,
    };
    if !right || known.ended || known.kind != kind {
        return Err(GuardError::EvidenceInvalid);
    }
    if known.waiting {
        return Err(GuardError::KeyWaiting { again: None });
    }
    let key = Some(known.key.clone());
    let (phone_key, approval_key) = match kind {
        KeyKind::Phone => (key, None),
        KeyKind::Approval => (None, key),
    };
    Ok(Enrolled {
        person: known.party.clone(),
        phone_key,
        approval_key,
    })
}

/// Checks one confirmation against the facts that the guard is about to act on.
pub(crate) fn confirm<A: Act>(
    desk: &mut Desk<'_>,
    register: Register<'_>,
    confirmation: &Confirmation,
    who: Who<'_>,
    facts: A,
) -> Result<Proven, GuardError> {
    let person = enrolled(confirmation, who, register.keys)?;
    check(desk, register, confirmation, &person, facts).map(|(proven, _)| proven)
}

/// As [`confirm`], for keys that do not come from the register: those of an enrolment.
pub(crate) fn check<A: Act>(
    desk: &mut Desk<'_>,
    register: Register<'_>,
    confirmation: &Confirmation,
    person: &Enrolled,
    facts: A,
) -> Result<(Proven, Approved<A>), GuardError> {
    let binding = read(confirmation)?.binding().clone();
    let home = desk.home;
    let proof = match &confirmation.pin_proof {
        Some(text) => Some(
            desk.open::<PinProof>(text, &home.pin, false)
                .ok_or(GuardError::EvidenceInvalid)?,
        ),
        None => None,
    };
    let method = match (
        confirmation.method,
        confirmation.key,
        &confirmation.signature,
        &proof,
    ) {
        (ConfirmationMethod::Signature, Some(key), Some(signature), None) => {
            Method::Signature { key, signature }
        }
        (ConfirmationMethod::Pin, Some(key), Some(signature), Some(proof)) => Method::Pin {
            key,
            signature,
            proof,
        },
        (ConfirmationMethod::Pin, None, None, Some(proof)) => Method::UssdPin { proof },
        _ => return Err(GuardError::EvidenceInvalid),
    };
    let evidence = proofs::Evidence {
        content: confirmation.content.as_bytes(),
        shown: confirmation.shown.as_bytes(),
        challenge: confirmation.challenge,
        device: &confirmation.device,
        method,
    };
    let known = Known {
        cell: &home.cell,
        person,
        releases: register.releases,
        now: desk.now,
    };
    let unspent = evidence.verify(facts, &binding, &known).map_err(refused)?;
    // Whether it was used before is asked in the transaction that stores the answer.
    let entry = unspent.entry();
    let approved = unspent.use_once(entry.entered()).map_err(refused)?;
    let recovered_at = proof
        .as_ref()
        .map(proofs::Statement::body)
        .filter(|proof| proof.set_by == PinWay::Recovered)
        .map(|proof| proof.set_at);
    let proven = Proven {
        person: approved.person().clone(),
        reference: binding.reference,
        hash: approved.signed_hash(),
        key: confirmation.key,
        ussd: confirmation.key.is_none(),
        recovered_at,
    };
    Ok((proven, approved))
}

/// Another content is told from every other fault, because it says which part has lied.
const fn refused(refusal: Refusal) -> GuardError {
    match refusal {
        Refusal::Differs => GuardError::ContentDiffers,
        _ => GuardError::EvidenceInvalid,
    }
}
