// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a confirmation of a phone, against the keys that this module holds and, for a
//! PIN, the statement of the PIN service.

use proofs::{
    Act, Binding, Content, Enrolled, Evidence, Expected, Hash, Known, Method, Object, PartyId,
    PersonKey, PhoneSignature, PinProof, Statement, Text, Tolerance, Value, Word,
};

use crate::IdentityError;
use crate::module::{Fault, Trust};

/// The largest evidence that is read.
const LIMIT: usize = 16 * 1024;

/// A confirmation as it was received; nothing of it is believed.
pub(crate) struct Sent {
    pub(crate) content: String,
    pub(crate) shown: String,
    pub(crate) challenge: Option<Hash>,
    pub(crate) signature: PhoneSignature,
    pub(crate) key: Hash,
    pub(crate) device: Text,
    /// The statement of the PIN service; absent after finger or face.
    pub(crate) pin_proof: Option<String>,
}

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

fn text(object: &mut Object, name: &str) -> Option<String> {
    match object.take(name)? {
        Value::Text(text) => Some(text),
        Value::List(_) => None,
    }
}

impl Sent {
    /// Reads the evidence of `contracts/proofs.md` §3 and refuses every other member.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, Fault> {
        Self::members(bytes).ok_or(WRONG)
    }

    fn members(bytes: &[u8]) -> Option<Self> {
        let mut object = Object::read(bytes, LIMIT).ok()?;
        let object = &mut object;
        let method = text(object, "method")?;
        let sent = Self {
            content: text(object, "content")?,
            shown: text(object, "shown")?,
            challenge: Some(Hash::read(&text(object, "challenge")?).ok()?),
            signature: PhoneSignature::read(&text(object, "signature")?).ok()?,
            key: Hash::read(&text(object, "key")?).ok()?,
            device: Text::read(&text(object, "device")?).ok()?,
            pin_proof: text(object, "pin_proof"),
        };
        let fits = match method.as_str() {
            "pin" => sent.pin_proof.is_some(),
            "signature" => sent.pin_proof.is_none(),
            _ => false,
        };
        std::mem::take(object).finish().ok()?;
        fits.then_some(sent)
    }

    /// The one text of this evidence, as it is kept with the session.
    pub(crate) fn write(&self) -> Option<Vec<u8>> {
        let mut object = Object::new();
        let method = if self.pin_proof.is_some() {
            "pin"
        } else {
            "signature"
        };
        let members = [
            ("method", method.to_owned()),
            ("content", self.content.clone()),
            ("shown", self.shown.clone()),
            ("challenge", Word::write(&self.challenge?)),
            ("signature", Word::write(&self.signature)),
            ("key", Word::write(&self.key)),
            ("device", self.device.as_str().to_owned()),
        ];
        let proof = self.pin_proof.clone().map(|proof| ("pin_proof", proof));
        for (name, value) in members.into_iter().chain(proof) {
            object.put(name, Value::Text(value)).ok()?;
        }
        Some(object.write().into_bytes())
    }

    /// Checks everything: the content is that of `facts` and `binding`, the key is one of the
    /// person, the signature holds and a PIN proof is for exactly this.
    pub(crate) fn check<A: Act>(
        &self,
        facts: A,
        binding: &Binding,
        (person, trust, now): (&Enrolled, &Trust, proofs::Instant),
    ) -> Result<(), Fault> {
        let cell = proofs::CellId::read(&trust.cell.to_string()).map_err(|_| WRONG)?;
        let pin = self
            .pin_proof
            .as_ref()
            .map(|proof| checked_pin(proof, trust, &cell, now))
            .transpose()?;
        let (key, signature) = (self.key, self.signature.as_bytes());
        let method = match &pin {
            Some(proof) => Method::Pin {
                key,
                signature,
                proof,
            },
            None => Method::Signature { key, signature },
        };
        let signed =
            proofs::SignedBytes::new(&cell, self.content.as_bytes(), self.shown.as_bytes());
        let evidence = Evidence {
            content: self.content.as_bytes(),
            shown: self.shown.as_bytes(),
            challenge: self.challenge.unwrap_or_else(|| signed.challenge()),
            device: &self.device,
            method,
        };
        let releases = proofs::Releases::new(trust.releases.clone()).map_err(|_| WRONG)?;
        let known = Known {
            cell: &cell,
            person,
            releases: &releases,
            now,
        };
        let unspent = evidence.verify(facts, binding, &known).map_err(|_| WRONG)?;
        // The single use is kept by the database: a sign-in becomes a session once, and a key
        // is added once.
        let usage = unspent.entry().entered();
        unspent.use_once(usage).map_err(|_| WRONG)?;
        Ok(())
    }
}

pub(crate) fn checked_pin(
    proof: &str,
    trust: &Trust,
    cell: &proofs::CellId,
    now: proofs::Instant,
) -> Result<Statement<proofs::Checked<PinProof>>, Fault> {
    let expected = Expected {
        issuer: &trust.pin_issuer,
        audience: &trust.audience,
        cell,
        env: trust.env,
        now,
        tolerance: Tolerance::default(),
    };
    let unused = Statement::received(proof.to_owned())
        .verify::<PinProof>(&expected, &trust.pin_keys)
        .map_err(|_| WRONG)?;
    let usage = unused.entry().entered();
    unused.use_once(usage).map_err(|_| WRONG)
}

/// The person with the keys of one phone as `usable_keys` returns them.
pub(crate) fn enrolled(party: &str, keys: &[(String, Vec<u8>, String)]) -> Result<Enrolled, Fault> {
    let key = |kind: &str| {
        keys.iter()
            .find(|(found, ..)| found == kind)
            .map(|(_, public, _)| PersonKey::new(public))
            .transpose()
            .map_err(|_| WRONG)
    };
    Ok(Enrolled {
        person: PartyId::read(party).map_err(|_| WRONG)?,
        phone_key: key("phone")?,
        approval_key: key("approval")?,
    })
}

/// Reads the content that was confirmed, to learn what the facts have to be compared with.
pub(crate) fn content_of(sent: &Sent) -> Result<Content, Fault> {
    Content::read(sent.content.as_bytes()).map_err(|_| WRONG)
}
