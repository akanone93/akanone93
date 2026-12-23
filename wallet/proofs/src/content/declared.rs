// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Documents and subjects of a change that a person can confirm. The module that owns an
//! operation declares its line here; the contract names none yet, so every one is refused.

use alloc::string::String;

use super::row::{RowType, RowValue};
use crate::words::Word;

/// The contracts and terms, by their code.
#[cfg(not(test))]
const DOCUMENTS: &[&str] = &[];

/// The operations that need an approval and are no payment.
#[cfg(not(test))]
const SUBJECTS: &[Subject] = &[];

#[cfg(test)]
use tests::{DOCUMENTS, SUBJECTS};

/// A contract or terms of the closed list. Another code is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Document(pub(super) &'static str);

impl Word for Document {
    fn guess(text: &str) -> Option<Self> {
        let known = DOCUMENTS.iter().find(|known| **known == text)?;
        Some(Self(known))
    }

    fn write(&self) -> String {
        self.0.into()
    }
}

/// What an operation changes, with the types of its values, from the closed list. Another code is
/// refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Subject {
    /// The code.
    pub(super) code: &'static str,
    /// Type of `old_value`, where it helps.
    pub(super) old: Option<RowType>,
    /// Type of `new_value`.
    pub(super) new: RowType,
    /// The codes that its values can have, where their type is `code`.
    pub(super) codes: &'static [&'static str],
}

impl Subject {
    /// Whether these are values of this subject.
    pub(super) fn takes(&self, old: Option<&RowValue>, new: &RowValue) -> bool {
        let fits = |value: &RowValue, kind: RowType| {
            value.kind() == kind
                && (kind != RowType::Code || self.codes.contains(&value.write().as_str()))
        };
        let old_fits = old.is_none_or(|old| self.old.is_some_and(|kind| fits(old, kind)));
        old_fits && fits(new, self.new)
    }
}

impl Word for Subject {
    fn guess(text: &str) -> Option<Self> {
        SUBJECTS.iter().find(|known| known.code == text).copied()
    }

    fn write(&self) -> String {
        self.code.into()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]
mod tests {
    use super::{Document, Subject};
    use crate::content::row::{RowType, RowValue};
    use crate::{Accept, Binding, Change, Channel, Content, Hash, Refusal, Word, content};

    pub(super) const DOCUMENTS: &[&str] = &["test_terms"];
    pub(super) const SUBJECTS: &[Subject] = &[
        Subject {
            code: "test_helper",
            old: None,
            new: RowType::Name,
            codes: &[],
        },
        Subject {
            code: "test_mode",
            old: Some(RowType::Code),
            new: RowType::Code,
            codes: &["wide", "narrow"],
        },
    ];

    fn w<W: Word>(text: &str) -> W {
        W::read(text).unwrap()
    }

    fn change(subject: &str, old: Option<(RowType, &str)>, new: (RowType, &str)) -> Change {
        let value = |(kind, text)| RowValue::read(kind, text).unwrap();
        Change {
            subject: w(subject),
            old_value: old.map(value),
            new_value: value(new),
        }
    }

    fn made(facts: &Change, channel: Channel) -> Result<alloc::string::String, Refusal> {
        let binding = Binding {
            reference: w("apr_01jv0000000000000000000000"),
            until: w("2026-12-22T09:20:04.120Z"),
        };
        content(facts, &binding, channel)?.write()
    }

    // Verifies: PRF-019.
    #[test]
    fn a_change_has_the_types_that_its_subject_declares() {
        let code = |text| (RowType::Code, text);
        let right = change("test_mode", Some(code("wide")), code("narrow"));
        let text = made(&right, Channel::App).unwrap();
        assert!(Content::read(text.as_bytes()).is_ok());
        for (one, other) in [
            (r#""narrow""#, r#""narrower""#),
            ("test_mode", "test_other"),
            (
                r#""type":"code","value":"narrow""#,
                r#""type":"text","value":"narrow""#,
            ),
            ("test_mode", "test_helper"),
        ] {
            let changed = text.replace(one, other);
            assert_ne!(changed, text);
            assert_eq!(
                Content::read(changed.as_bytes()).err(),
                Some(Refusal::Content)
            );
        }
        for wrong in [
            change("test_mode", None, code("other")),
            change("test_mode", Some((RowType::Text, "wide")), code("narrow")),
            change(
                "test_helper",
                Some((RowType::Name, "A")),
                (RowType::Name, "B"),
            ),
            change("test_helper", None, (RowType::Text, "B")),
        ] {
            assert_eq!(made(&wrong, Channel::App).err(), Some(Refusal::Content));
        }
    }

    // Verifies: PRF-018.
    #[test]
    fn a_name_in_a_change_is_masked_on_ussd() {
        let facts = change("test_helper", None, (RowType::Name, "Abebe Bikila"));
        assert!(made(&facts, Channel::App).unwrap().contains("Abebe Bikila"));
        let short = made(&facts, Channel::Ussd).unwrap();
        assert!(short.contains("\u{22}Ab\u{2022} Bi\u{2022}\u{22}"));
    }

    // Verifies: PRF-019.
    #[test]
    fn a_document_is_one_of_the_list() {
        let facts = Accept {
            document: w("test_terms"),
            pages: 3,
            content: Hash::of(b"terms"),
        };
        let binding = Binding {
            reference: w("apr_01jv0000000000000000000000"),
            until: w("2026-12-22T09:20:04.120Z"),
        };
        let text = content(&facts, &binding, Channel::App)
            .unwrap()
            .write()
            .unwrap();
        assert!(Content::read(text.as_bytes()).is_ok());
        assert!(Content::read(text.replace("test_terms", "terms").as_bytes()).is_err());
        assert!(Document::read("terms").is_err());
    }
}
