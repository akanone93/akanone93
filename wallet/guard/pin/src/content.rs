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
    /// Reads the exact bytes and refuses every form that the contract does not know.
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let (content, first) = match Content::read(bytes) {
            Ok(content) => {
                let first = content.hash();
                (content, first)
            }
            Err(_) => with_entry(bytes)?,
        };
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
            first,
            phone,
        })
    }

    /// The purpose for which the PIN is asked follows from the act.
    pub(crate) const fn purpose(&self) -> PinPurpose {
        self.act.purpose()
    }
}

/// At a registration the content `phone_add` names the hash of the first envelope. The library
/// knows this act only without the member `hash`. In the canonical form it stands right after
/// the act, so it is read here and the rest is read by the library.
fn with_entry(bytes: &[u8]) -> Option<(Content, Option<Hash>)> {
    const ACT: &str = r#"{"act":"phone_add","#;
    let rest = std::str::from_utf8(bytes).ok()?.strip_prefix(ACT)?;
    let (hash, rest) = rest.strip_prefix(r#""hash":""#)?.split_once(r#"","#)?;
    let hash = Hash::read(hash).ok()?;
    let content = Content::read(format!("{ACT}{rest}").as_bytes()).ok()?;
    (content.act() == ActCode::PhoneAdd).then_some((content, Some(hash)))
}

#[cfg(test)]
#[allow(clippy::manual_assert_eq)]
mod tests {
    use super::Confirmed;
    use proofs::{Binding, Channel, Entry, Hash, PhoneAdd, Word as _, content};

    fn binding() -> Binding {
        Binding {
            reference: proofs::Reference::read("ses_01jv0000000000000000000000").unwrap(),
            until: proofs::Instant::read("2026-12-22T09:20:04.120Z").unwrap(),
        }
    }

    // Verifies: IDN-115.
    #[test]
    fn an_enrolment_with_the_hash_of_the_first_entry_is_read_in_one_form_only() {
        let facts = PhoneAdd {
            model: proofs::Line::read("Model 1").unwrap(),
            phone_key: Hash::of(b"phone"),
            approval_key: Some(Hash::of(b"approval")),
            first_envelope: None,
        };
        let plain = content(&facts, &binding(), Channel::App).unwrap();
        let plain = plain.write().unwrap();
        let read = Confirmed::read(plain.as_bytes()).unwrap();
        assert!(read.first.is_none());
        assert!(read.phone.unwrap().phone_key == Hash::of(b"phone"));

        let hash = Hash::of(b"envelope").write();
        let act = r#"{"act":"phone_add","#;
        let named = plain.replace(act, &format!(r#"{act}"hash":"{hash}","#));
        let read = Confirmed::read(named.as_bytes()).unwrap();
        assert_eq!(read.first, Some(Hash::of(b"envelope")));
        assert!(read.phone.unwrap().approval_key == Some(Hash::of(b"approval")));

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
            let content = content(&entry, &binding(), Channel::Ussd).unwrap();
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
