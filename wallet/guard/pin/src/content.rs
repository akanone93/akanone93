// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a person has confirmed with a PIN, as far as this service decides by it.

use proofs::{ActCode, Content, Hash, PinPurpose, Reference, RowKey, Word as _};

/// The parts of a content that count here.
pub(crate) struct Confirmed {
    pub(crate) act: ActCode,
    pub(crate) reference: Reference,
    /// Of the envelope with the first entry of a new PIN.
    pub(crate) first: Option<Hash>,
    /// The keys of the act `phone_add`.
    pub(crate) phone: Option<PhoneKeys>,
}

/// The thumbprints that an enrolment names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PhoneKeys {
    pub(crate) phone_key: Hash,
    pub(crate) approval_key: Option<Hash>,
}

impl Confirmed {
    /// Reads the exact bytes through the library of proofs, which is the only reader: it refuses
    /// every form that the contract does not know.
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let content = Content::read(bytes).ok()?;
        let key = |key| content.row(key).map(|value| Hash::read(&value.write()));
        let phone = match content.act() {
            ActCode::PhoneAdd => Some(PhoneKeys {
                phone_key: key(RowKey::PhoneKey)?.ok()?,
                approval_key: key(RowKey::ApprovalKey).transpose().ok()?,
            }),
            _ => None,
        };
        Some(Self {
            act: content.act(),
            reference: content.binding().reference.clone(),
            first: content.hash(),
            phone,
        })
    }

    /// The purpose for which the PIN is asked follows from the act.
    pub(crate) const fn purpose(&self) -> PinPurpose {
        self.act.purpose()
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::manual_assert_eq,
        reason = "the assertion says what was expected"
    )]

    use super::Confirmed;
    use proofs::{Binding, Channel, Entry, Hash, PhoneAdd, Word as _, content};

    const SESSION: &str = "ses_01jv0000000000000000000000";
    const APPROVAL: &str = "apr_01jv0000000000000000000000";
    const REGISTRATION: &str = "app_01jv0000000000000000000000";

    fn binding(reference: &str) -> Binding {
        Binding {
            reference: proofs::Reference::read(reference).unwrap(),
            until: proofs::Instant::read("2026-12-22T09:20:04.120Z").unwrap(),
        }
    }

    fn enrolment(first_envelope: Option<Hash>, reference: &str) -> String {
        let facts = PhoneAdd {
            model: proofs::Line::read("Model 1").unwrap(),
            phone_key: Hash::of(b"phone"),
            approval_key: Some(Hash::of(b"approval")),
            first_envelope,
        };
        let content = content(&facts, &binding(reference), Channel::App).unwrap();
        content.write().unwrap()
    }

    // Verifies: IDN-115.
    #[test]
    fn an_enrolment_names_the_first_entry_at_a_registration_only() {
        let envelope = Hash::of(b"envelope");
        let named = enrolment(Some(envelope), REGISTRATION);
        let read = Confirmed::read(named.as_bytes()).unwrap();
        assert_eq!(read.first, Some(envelope));
        assert!(read.phone.unwrap().approval_key == Some(Hash::of(b"approval")));

        for further in [SESSION, APPROVAL] {
            let plain = enrolment(None, further);
            let read = Confirmed::read(plain.as_bytes()).unwrap();
            assert!(read.first.is_none());
            assert!(read.phone.unwrap().phone_key == Hash::of(b"phone"));
            let moved = named.replace(REGISTRATION, further);
            assert!(Confirmed::read(moved.as_bytes()).is_none(), "{further}");
        }

        let hash = envelope.write();
        let act = r#"{"act":"phone_add","#;
        for wrong in [
            named.replace(&hash, &format!("{hash}=")),
            named.replace(&hash, ""),
            named.replace(r#""hash":"#, r#""hash": "#),
            named.replace(act, &format!(r#"{act}"hash":"{hash}","#)),
            format!("{named} "),
        ] {
            assert!(Confirmed::read(wrong.as_bytes()).is_none(), "{wrong}");
        }
    }

    // Verifies: IDN-115.
    #[test]
    fn a_later_entry_names_the_first_and_the_first_names_none() {
        let written = |entry: Entry| {
            let content = content(&entry, &binding(SESSION), Channel::Ussd).unwrap();
            content.write().unwrap()
        };
        let first = Hash::of(b"envelope");
        let again = Confirmed::read(written(Entry::PinAgain(first)).as_bytes()).unwrap();
        assert_eq!(again.first, Some(first));
        let new = Confirmed::read(written(Entry::PinNew).as_bytes()).unwrap();
        assert_eq!(new.first, None);
        assert!(new.phone.is_none());
    }
}
