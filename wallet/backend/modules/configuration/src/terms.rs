// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The documents `terms`: which text of which purpose is in force. The name of a document is the
//! ID of its text. The wording itself belongs to the platform; its SHA-256 for each language
//! stands here, so that a recorded acceptance says for good which words were shown.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::{Code, Language};
use kit_ids::CalendarDate;
use serde_json::Value;

use crate::checks::Documents;

/// The kind of these documents.
pub const KIND: &str = "terms";

/// The purposes that are accepted and not consented to (consent.md §15).
const ACCEPTED: [&str; 2] = ["terms", "privacy_notice"];

/// One version of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// The text.
    pub text: Code,
    /// Its version.
    pub version: Code,
    /// The first day on which it is in force.
    pub from: CalendarDate,
    /// The last day on which a customer can go on without having accepted it; nothing for a
    /// notice and for a consent.
    pub accept_by: Option<CalendarDate>,
    /// The languages in which it exists.
    pub languages: BTreeSet<String>,
}

impl Version {
    /// Whether the text exists in this language.
    #[must_use]
    pub fn speaks(&self, language: &str) -> bool {
        self.languages.contains(language)
    }
}

/// Every text of a release by its purpose, the oldest version first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Terms(BTreeMap<String, Vec<Version>>);

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn day(value: &Value, name: &str) -> Option<CalendarDate> {
    CalendarDate::parse(text(value, name)?).ok()
}

fn languages(value: &Value) -> Option<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    for one in value.get("texts")?.as_array()? {
        let language = Language::parse(text(one, "language")?).ok()?;
        let digest = text(one, "sha256")?.bytes();
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if digest.len() != 64 || !digest.into_iter().all(hex) {
            return None;
        }
        if !found.insert(language.as_str().to_owned()) {
            return None;
        }
    }
    (!found.is_empty()).then_some(found)
}

/// A version; nothing if its dates do not fit its mode. Only an acceptance has a mode.
fn version(id: &Code, accepted: bool, value: &Value) -> Option<Version> {
    let from = day(value, "from")?;
    let accept_by = match (accepted, text(value, "mode")) {
        (true, Some("must_accept")) => Some(day(value, "acceptBy").filter(|by| *by > from)?),
        (true, Some("notice")) | (false, None) => {
            if value.get("acceptBy").is_some() {
                return None;
            }
            None
        }
        _ => return None,
    };
    Some(Version {
        text: id.clone(),
        version: Code::parse(text(value, "version")?).ok()?,
        from,
        accept_by,
        languages: languages(value)?,
    })
}

fn versions(name: &str, accepted: bool, document: &Value) -> Option<Vec<Version>> {
    let id = Code::parse(name).ok()?;
    let all = document.get("versions")?.as_array()?.iter();
    let all: Vec<Version> = all
        .map(|value| version(&id, accepted, value))
        .collect::<Option<_>>()?;
    let rising = all.windows(2).all(|two| match two {
        [one, next] => one.from < next.from,
        _ => true,
    });
    let named: BTreeSet<&str> = all.iter().map(|one| one.version.as_str()).collect();
    (!all.is_empty() && rising && named.len() == all.len()).then_some(all)
}

impl Terms {
    /// Reads every document of the kind; nothing if one of them cannot be used, or if two of
    /// them are of one purpose, because nobody could say which text is in force.
    #[must_use]
    pub fn of(documents: &Documents) -> Option<Self> {
        let mut found = BTreeMap::new();
        for ((_, name), document) in documents.iter().filter(|((kind, _), _)| kind == KIND) {
            let purpose = text(document, "purpose")?;
            let all = versions(name, ACCEPTED.contains(&purpose), document)?;
            if found.insert(purpose.to_owned(), all).is_some() {
                return None;
            }
        }
        Some(Self(found))
    }

    /// The version of the text of a purpose that is in force on a day.
    #[must_use]
    pub fn on(&self, purpose: &str, day: CalendarDate) -> Option<&Version> {
        self.0.get(purpose)?.iter().rev().find(|v| v.from <= day)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use serde_json::json;

    use super::*;

    fn at(day: &str) -> CalendarDate {
        CalendarDate::parse(day).unwrap()
    }

    fn documents(all: &[(&str, Value)]) -> Documents {
        let all = all.iter().cloned();
        all.map(|(name, value)| ((KIND.to_owned(), name.to_owned()), value))
            .collect()
    }

    fn general() -> Value {
        let texts = json!([{"language": "en", "sha256": "ab".repeat(32)}]);
        json!({"purpose": "terms", "versions": [
            {"version": "1", "from": "2026-01-01", "mode": "notice", "texts": texts},
            {"version": "2", "from": "2027-01-01", "mode": "must_accept",
                "acceptBy": "2027-03-01", "texts": texts}]})
    }

    // Verifies: CNS-003, CNS-030.
    #[test]
    fn the_newest_version_that_has_begun_is_in_force() {
        let terms = Terms::of(&documents(&[("general", general())])).unwrap();
        assert!(terms.on("terms", at("2025-12-31")).is_none());
        let first = terms.on("terms", at("2026-12-31")).unwrap();
        assert_eq!((first.version.as_str(), first.accept_by), ("1", None));
        assert!(first.speaks("en") && !first.speaks("fr"));
        let second = terms.on("terms", at("2027-01-01")).unwrap();
        assert_eq!(second.accept_by, Some(at("2027-03-01")));
        assert!(terms.on("marketing", at("2027-01-01")).is_none());
        assert_eq!(Terms::of(&Documents::default()), Some(Terms::default()));
    }

    // Verifies: CFG-001, CNS-001, CNS-030.
    #[test]
    fn a_text_that_nobody_could_accept_refuses_the_document() {
        let changes: [(&str, Value); 9] = [
            ("/versions", json!([])),
            ("/versions/1/from", json!("2026-01-01")),
            ("/versions/1/from", json!("2027-02-30")),
            ("/versions/1/version", json!("1")),
            ("/versions/1/acceptBy", json!("2027-01-01")),
            ("/versions/1/mode", json!("notice")),
            ("/versions/0/mode", json!("must_accept")),
            ("/versions/0/texts", json!([])),
            ("/versions/0/texts/0/sha256", json!("AB".repeat(32))),
        ];
        for (place, value) in changes {
            let mut wrong = general();
            *wrong.pointer_mut(place).unwrap() = value.clone();
            let read = Terms::of(&documents(&[("general", wrong)]));
            assert!(read.is_none(), "{place} {value}");
        }
        // Two texts of one purpose, and a consent that somebody must accept.
        let two = [("general", general()), ("other", general())];
        assert!(Terms::of(&documents(&two)).is_none());
        let mut forced = general();
        forced["purpose"] = json!("marketing");
        assert!(Terms::of(&documents(&[("forced", forced)])).is_none());
    }
}
