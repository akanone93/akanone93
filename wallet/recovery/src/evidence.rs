// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The confirmation of a person, checked again with the shared library: the content is written
//! again from the movement, then release, signature and PIN proof are verified (RCV-005,
//! proofs §2.2). What this cannot read is not a proof.

use proofs::{
    Binding, Currency, Destination, Enrolled, Evidence, Expected, Hash, Instant, Known, Label,
    Method, Money, MovementType, Name, NameCheck, Object, Payee, PayeeName, Payment, PersonKey,
    PhoneSignature, PinProof, RegisterEntry, RowKey, RowValue, Statement, Step, Text, Tolerance,
    Word as _,
};
use wallet_verify::text;

use crate::Fault;
use crate::model::Movement;
use crate::ports::{Keyring, Trust};

/// The evidence as it was sealed: the members of the contract, and on USSD the full name.
struct Sent {
    content: String,
    shown: String,
    challenge: Hash,
    device: Text,
    signed: Option<(Hash, PhoneSignature)>,
    with_pin: bool,
    pin_proof: Option<String>,
    to_name: Option<String>,
}

fn sent(plain: &[u8]) -> Option<Sent> {
    let mut from = Object::read(plain, 32 * 1024).ok()?;
    let with_pin = match text(&mut from, "method").ok()?.as_str() {
        "pin" => true,
        "signature" => false,
        _ => return None,
    };
    let signature = text(&mut from, "signature").ok();
    let signed = match (signature, text(&mut from, "key").ok()) {
        (Some(signature), Some(key)) => Some((
            Hash::read(&key).ok()?,
            PhoneSignature::read(&signature).ok()?,
        )),
        (None, None) => None,
        _ => return None,
    };
    let sent = Sent {
        content: text(&mut from, "content").ok()?,
        shown: text(&mut from, "shown").ok()?,
        challenge: Hash::read(&text(&mut from, "challenge").ok()?).ok()?,
        device: Text::read(&text(&mut from, "device").ok()?).ok()?,
        signed,
        with_pin,
        pin_proof: text(&mut from, "pin_proof").ok(),
        to_name: text(&mut from, "to_name").ok(),
    };
    from.finish().ok()?;
    (sent.pin_proof.is_some() == with_pin).then_some(sent)
}

/// What a sealed proof is worth.
pub(crate) enum Proof {
    /// A genuine confirmation of exactly this movement.
    Genuine(Confirmed),
    /// Not genuine, or of something else.
    False,
    /// Of a kind that this build has no definition for: it may be genuine.
    Unreadable,
}

/// A genuine confirmation of exactly this movement.
pub(crate) struct Confirmed {
    /// The receiver as the person saw it.
    pub(crate) to: String,
    /// What counts once.
    pub(crate) reference: String,
}

/// Exchange, a later day and acting for another have no definition here.
fn unreadable(seen: &proofs::Content) -> bool {
    let foreign = [RowKey::Date, RowKey::From, RowKey::Received];
    foreign.iter().any(|k| seen.row(*k).is_some()) || seen.for_party().is_some()
}

/// The payment that the movement makes, with the payee and name of the content.
fn payment(m: &Movement, seen: &proofs::Content, full_name: Option<&str>) -> Option<Payment> {
    let row = |key| seen.row(key);
    let to = match row(RowKey::ToAccount)? {
        RowValue::Phone(phone) => Destination::Phone(phone.clone()),
        RowValue::Account(number) => Destination::Number(Label::read(&number.write()).ok()?),
        value => Destination::read(&value.write()).ok()?,
    };
    let name = match (full_name, row(RowKey::ToName)) {
        (Some(full), _) => Some(Name::read(full).ok()?),
        (None, Some(RowValue::Name(name))) => Some(name.clone()),
        _ => None,
    };
    let check = match row(RowKey::NameCheck) {
        Some(value) => NameCheck::read(&value.write()).ok()?,
        None => NameCheck::Confirmed,
    };
    let name = match (check, name) {
        (NameCheck::Confirmed, Some(name)) => PayeeName::Confirmed(name),
        (NameCheck::Differs, Some(name)) => PayeeName::Differs(name),
        (NameCheck::NotChecked, name) => PayeeName::NotChecked(name),
        _ => return None,
    };
    let currency = Currency::read(&m.currency).ok()?;
    let money = |minor| Money::new(minor, currency.clone()).ok();
    Some(Payment {
        movement: MovementType::read(&m.kind).ok()?,
        step: Step::Order,
        amount: money(m.amount)?,
        payee: Payee::new(to, None).ok()?,
        name,
        charges: money(m.total.checked_sub(m.amount)?)?,
        exchange: None,
        date: None,
        from: None,
    })
}

fn method<'a>(
    sent: &'a Sent,
    pin: Option<&'a Statement<proofs::Checked<PinProof>>>,
) -> Option<Method<'a>> {
    Some(match (&sent.signed, pin, sent.with_pin) {
        (Some((key, signature)), None, false) => Method::Signature {
            key: *key,
            signature: signature.as_bytes(),
        },
        (Some((key, signature)), Some(proof), true) => Method::Pin {
            key: *key,
            signature: signature.as_bytes(),
            proof,
        },
        (None, Some(proof), true) => Method::UssdPin { proof },
        _ => return None,
    })
}

impl<T: Trust> Keyring<T> {
    pub(crate) fn pin(
        &self,
        statement: String,
        now: Instant,
    ) -> Option<Statement<proofs::Checked<PinProof>>> {
        let (stamp, keys) = &self.pins;
        let expected = Expected {
            issuer: stamp.issuer.as_str(),
            audience: stamp.audience.as_str(),
            cell: &self.cell,
            env: stamp.env,
            now,
            tolerance: Tolerance::from_millis(5_000).ok()?,
        };
        Statement::received(statement)
            .check::<PinProof>(&expected, keys, RegisterEntry::entered)
            .ok()
    }

    /// The keys of a person, from the copy that is not the old cell.
    pub(crate) fn enrolled(
        &self,
        party: &str,
        thumbprint: Option<Hash>,
    ) -> Result<Option<Enrolled>, Fault> {
        let held = self.trust.person_keys(party)?;
        let named = |kind: &str| {
            held.iter()
                .filter(|(k, _)| k == kind)
                .filter_map(|(_, public)| PersonKey::new(public).ok())
                .find(|key| Some(key.thumbprint()) == thumbprint)
        };
        Ok(proofs::PartyId::read(party).ok().map(|person| Enrolled {
            person,
            phone_key: named("phone"),
            approval_key: named("approval"),
        }))
    }

    /// What the sealed bytes prove about this movement. Every check is that of the shared
    /// library.
    pub(crate) fn confirmed(&self, sealed: &[u8], m: &Movement) -> Result<Proof, Fault> {
        let plain = self.trust.unseal(sealed)?;
        let Some(sent) = sent(&plain) else {
            return Ok(Proof::False);
        };
        let Ok(seen) = proofs::Content::read(sent.content.as_bytes()) else {
            return Ok(Proof::False);
        };
        if unreadable(&seen) {
            return Ok(Proof::Unreadable);
        }
        let Some(person) = self.enrolled(&m.party, sent.signed.map(|(key, _)| key))? else {
            return Ok(Proof::False);
        };
        let genuine = self.genuine(&sent, &seen, m, &person);
        Ok(genuine.map_or(Proof::False, Proof::Genuine))
    }

    fn genuine(
        &self,
        sent: &Sent,
        seen: &proofs::Content,
        m: &Movement,
        person: &Enrolled,
    ) -> Option<Confirmed> {
        let payment = payment(m, seen, sent.to_name.as_deref())?;
        let now = Instant::from_millis(m.created_ms).ok()?;
        let pin = match sent.pin_proof.clone() {
            Some(statement) => Some(self.pin(statement, now)?),
            None => None,
        };
        let evidence = Evidence {
            content: sent.content.as_bytes(),
            shown: sent.shown.as_bytes(),
            challenge: sent.challenge,
            device: &sent.device,
            method: method(sent, pin.as_ref())?,
        };
        let known = Known {
            cell: &self.cell,
            person,
            releases: &self.releases,
            now,
        };
        let binding: &Binding = seen.binding();
        let unspent = evidence.verify(payment, binding, &known).ok()?;
        Some(Confirmed {
            to: seen.row(RowKey::ToAccount)?.write(),
            reference: format!("confirmation/{}", unspent.entry().name().write()),
        })
    }
}
