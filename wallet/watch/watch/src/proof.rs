// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The confirmation of a person, checked again by the watch with the shared library: the content
//! is written again from the movement, then release, signature and PIN proof are verified
//! (SAF-010 checks 1 and 2, proofs §2.2).

use proofs::{
    Binding, Currency, Destination, Enrolled, Evidence, Expected, Hash, Instant, Known, Label,
    Method, Money, MovementType, Name, NameCheck, Object, Payee, PayeeName, Payment, PersonKey,
    PhoneSignature, PinProof, RegisterEntry, Release, Releases, RowKey, RowValue, Statement, Step,
    Text, Tolerance, Word as _,
};
use wallet_verify::text;

use crate::Keyring;

/// The evidence as `identity` sealed it: the members of the contract, and on USSD the full name.
struct Sent {
    content: String,
    shown: String,
    challenge: Hash,
    device: Text,
    /// Signature and thumbprint; none on USSD.
    signed: Option<(Hash, PhoneSignature)>,
    with_pin: bool,
    pin_proof: Option<String>,
    to_name: Option<String>,
}

fn optional(from: &mut Object, name: &str) -> Option<String> {
    text(from, name).ok()
}

fn sent(plain: &[u8]) -> Option<Sent> {
    let mut from = Object::read(plain, 32 * 1024).ok()?;
    let with_pin = match text(&mut from, "method").ok()?.as_str() {
        "pin" => true,
        "signature" => false,
        _ => return None,
    };
    let signature = optional(&mut from, "signature");
    let key = optional(&mut from, "key");
    let signed = match (signature, key) {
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
        pin_proof: optional(&mut from, "pin_proof"),
        to_name: optional(&mut from, "to_name"),
    };
    from.finish().ok()?;
    (sent.pin_proof.is_some() == with_pin).then_some(sent)
}

/// What the movement does, as the books of the watch have it.
pub(crate) struct Facts<'a> {
    pub(crate) kind: &'a str,
    pub(crate) party: &'a str,
    pub(crate) currency: &'a str,
    pub(crate) amount: u64,
    pub(crate) total: u64,
    pub(crate) created_ms: u64,
    /// Where an outside payment goes, by its instruction. Inside, the signed content names the
    /// payee and the caller compares it with the credited account.
    pub(crate) destination: Option<&'a str>,
}

/// A genuine confirmation of exactly this movement.
pub(crate) struct Confirmed {
    /// The payee as the person saw it.
    pub(crate) to: String,
    /// What counts once: `confirmation/<ref>`.
    pub(crate) reference: String,
    /// Until when the confirmation was good.
    pub(crate) until_ms: u64,
    /// Typed on the line of an operator: the session.
    pub(crate) ussd_session: Option<String>,
}

/// Why there is no confirmation.
pub(crate) enum Refused {
    /// The proof is not genuine or says something else.
    False,
    /// This build has no definition with which it could be checked.
    Unproven,
}

/// The keys of the paying person, from the watch's own copy.
pub(crate) struct PersonKeys(pub(crate) Vec<(String, Vec<u8>)>);

impl PersonKeys {
    fn named(&self, kind: &str, thumbprint: Option<Hash>) -> Option<PersonKey> {
        self.0
            .iter()
            .filter(|(k, _)| k == kind)
            .filter_map(|(_, public)| PersonKey::new(public).ok())
            .find(|key| Some(key.thumbprint()) == thumbprint)
    }
}

/// The payment that the movement makes, with the payee and name of the content.
fn payment(
    facts: &Facts<'_>,
    seen: &proofs::Content,
    full_name: Option<&str>,
) -> Result<Payment, Refused> {
    let row = |key| seen.row(key);
    // Exchange, a later day and acting for another have no definition here.
    if [RowKey::Date, RowKey::From, RowKey::Received]
        .iter()
        .any(|k| row(*k).is_some())
        || seen.for_party().is_some()
    {
        return Err(Refused::Unproven);
    }
    let to = match (facts.destination, row(RowKey::ToAccount)) {
        (Some(to), _) => Destination::read(to).ok(),
        (None, Some(RowValue::Phone(phone))) => Some(Destination::Phone(phone.clone())),
        (None, Some(RowValue::Account(number))) => {
            Label::read(&number.write()).ok().map(Destination::Number)
        }
        _ => None,
    };
    let to = to.ok_or(Refused::Unproven)?;
    let name = match (full_name, row(RowKey::ToName)) {
        (Some(full), _) => Some(Name::read(full).map_err(|_| Refused::False)?),
        (None, Some(RowValue::Name(name))) => Some(name.clone()),
        _ => None,
    };
    let check = match row(RowKey::NameCheck) {
        Some(value) => NameCheck::read(&value.write()).map_err(|_| Refused::False)?,
        None => NameCheck::Confirmed,
    };
    let name = match (check, name) {
        (NameCheck::Confirmed, Some(name)) => PayeeName::Confirmed(name),
        (NameCheck::Differs, Some(name)) => PayeeName::Differs(name),
        (NameCheck::NotChecked, name) => PayeeName::NotChecked(name),
        _ => return Err(Refused::False),
    };
    let currency = Currency::read(facts.currency).map_err(|_| Refused::Unproven)?;
    let money = |minor| Money::new(minor, currency.clone()).map_err(|_| Refused::Unproven);
    let charges = facts
        .total
        .checked_sub(facts.amount)
        .ok_or(Refused::False)?;
    Ok(Payment {
        movement: MovementType::read(facts.kind).map_err(|_| Refused::Unproven)?,
        step: Step::Order,
        amount: money(facts.amount)?,
        payee: Payee::new(to, None).map_err(|_| Refused::Unproven)?,
        name,
        charges: money(charges)?,
        exchange: None,
        date: None,
        from: None,
    })
}

fn method<'a>(
    sent: &'a Sent,
    pin: Option<&'a Statement<proofs::Checked<PinProof>>>,
) -> Result<Method<'a>, Refused> {
    Ok(match (&sent.signed, pin, sent.with_pin) {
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
        _ => return Err(Refused::False),
    })
}

impl Keyring {
    /// Checks the sealed evidence against the movement. Every check is that of the shared
    /// library; a PIN proof counts only as the statement of the PIN service.
    pub(crate) fn confirmed(
        &self,
        plain: &[u8],
        facts: &Facts<'_>,
        keys: &PersonKeys,
        releases: Vec<Release>,
    ) -> Result<Confirmed, Refused> {
        let sent = sent(plain).ok_or(Refused::False)?;
        let seen = proofs::Content::read(sent.content.as_bytes()).map_err(|_| Refused::False)?;
        let payment = payment(facts, &seen, sent.to_name.as_deref())?;
        let now = Instant::from_millis(facts.created_ms).map_err(|_| Refused::False)?;
        let pin = sent.pin_proof.clone().map(|p| self.pin(p, now));
        let pin = pin.transpose()?;
        let thumbprint = sent.signed.map(|(key, _)| key);
        let person = Enrolled {
            person: proofs::PartyId::read(facts.party).map_err(|_| Refused::False)?,
            phone_key: keys.named("phone", thumbprint),
            approval_key: keys.named("approval", thumbprint),
        };
        let method = method(&sent, pin.as_ref())?;
        let evidence = Evidence {
            content: sent.content.as_bytes(),
            shown: sent.shown.as_bytes(),
            challenge: sent.challenge,
            device: &sent.device,
            method,
        };
        let releases = Releases::new(releases).map_err(|_| Refused::False)?;
        let known = Known {
            cell: &self.cell,
            person: &person,
            releases: &releases,
            now,
        };
        let binding: &Binding = seen.binding();
        let unspent = evidence
            .verify(payment, binding, &known)
            .map_err(|_| Refused::False)?;
        Ok(Confirmed {
            until_ms: binding.until.as_millis(),
            to: seen.row(RowKey::ToAccount).ok_or(Refused::False)?.write(),
            reference: format!("confirmation/{}", unspent.entry().name().write()),
            ussd_session: sent
                .signed
                .is_none()
                .then(|| sent.device.as_str().to_owned()),
        })
    }

    fn pin(
        &self,
        text: String,
        now: Instant,
    ) -> Result<Statement<proofs::Checked<PinProof>>, Refused> {
        let (stamp, keys) = &self.pins;
        let expected = Expected {
            issuer: stamp.issuer.as_str(),
            audience: stamp.audience.as_str(),
            cell: &stamp.cell,
            env: stamp.env,
            now,
            tolerance: Tolerance::from_millis(5_000).map_err(|_| Refused::False)?,
        };
        Statement::received(text)
            .check::<PinProof>(&expected, keys, RegisterEntry::entered)
            .map_err(|_| Refused::False)
    }
}
