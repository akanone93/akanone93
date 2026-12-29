// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of the texts of a release (`RCH-001`, `RCH-003`, `RCH-005`): `config.Validate` and
//! CI refuse a release with a finding as `WLT-2451`.

use std::collections::BTreeMap;

use super::message::places;
use super::pack::{Text, TextPack};
use crate::ussd::is_clean;

/// A key that a release must have, and how long its text may be.
#[derive(Clone, Copy, Debug)]
pub struct Needed<'a> {
    /// The key.
    pub key: &'a str,
    /// Characters at most.
    pub longest: Option<usize>,
}

/// What is wrong with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFault {
    /// No text.
    Missing,
    /// The text of the first language.
    Untranslated,
    /// Longer than it may be.
    TooLong,
    /// Not well formed, or a place is missing, extra or of another kind.
    Places,
    /// A machine translation that nobody has checked.
    Draft,
    /// A control or direction character.
    Character,
    /// A piece of a sentence that is meant to be joined to another.
    Fragment,
    /// The words for a secret and for asking are missing or unchecked.
    Words,
}

/// One fault of one text in one language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFinding {
    /// The key; empty for the words of a language.
    pub key: String,
    /// The language.
    pub language: String,
    /// The fault.
    pub why: TextFault,
}

/// Whether one language is a variant of the other, so that the same text is no missing one.
fn related(one: &str, other: &str) -> bool {
    let base = |code: &str| code.split('-').next().unwrap_or_default().to_owned();
    base(one) == base(other)
}

fn faults(text: &Text, first: Option<(&str, &str)>, longest: Option<usize>) -> Vec<TextFault> {
    let mut found = Vec::new();
    let written = text.text.as_str();
    if written.trim().is_empty() {
        return vec![TextFault::Missing];
    }
    if text.draft {
        found.push(TextFault::Draft);
    }
    if longest.is_some_and(|longest| written.chars().count() > longest) {
        found.push(TextFault::TooLong);
    }
    if written.trim() != written {
        found.push(TextFault::Fragment);
    }
    if !is_clean(&written.replace('\n', " ")) {
        found.push(TextFault::Character);
    }
    match (places(written), first) {
        (Err(_), _) => found.push(TextFault::Places),
        (Ok(own), Some((source, _))) if places(source).ok().as_ref() != Some(&own) => {
            found.push(TextFault::Places);
        }
        _ => {}
    }
    let letters = written.chars().any(char::is_alphabetic);
    if letters && first.is_some_and(|(source, _)| source == written) {
        found.push(TextFault::Untranslated);
    }
    found
}

fn of_key(
    key: &str,
    translations: Option<&BTreeMap<String, Text>>,
    languages: &[String],
    longest: Option<usize>,
    found: &mut Vec<TextFinding>,
) {
    let mut first: Option<(&str, &str)> = None;
    for code in languages {
        let why = match translations.and_then(|t| t.get(code)) {
            None => vec![TextFault::Missing],
            Some(text) => {
                let source = first.filter(|(_, language)| !related(language, code));
                let why = faults(text, source, longest);
                first = first.or(Some((&text.text, code)));
                why
            }
        };
        found.extend(why.into_iter().map(|why| TextFinding {
            key: key.to_owned(),
            language: code.clone(),
            why,
        }));
    }
}

/// Every fault of a pack for the languages of the institution, the first one first. A release
/// passes only with an empty list; no language at all is a fault.
#[must_use]
pub fn check_pack(
    pack: &TextPack,
    languages: &[String],
    needed: &[Needed<'_>],
) -> Vec<TextFinding> {
    let whole = |language: &str| TextFinding {
        key: String::new(),
        language: language.to_owned(),
        why: TextFault::Words,
    };
    if languages.is_empty() {
        return vec![whole("")];
    }
    let without = languages.iter().filter(|code| pack.words(code).is_none());
    let mut found: Vec<_> = without.map(|code| whole(code)).collect();
    let mut keys: BTreeMap<&str, Option<usize>> =
        pack.texts.keys().map(|key| (key.as_str(), None)).collect();
    keys.extend(needed.iter().map(|n| (n.key, n.longest)));
    for (key, longest) in keys {
        of_key(key, pack.texts.get(key), languages, longest, &mut found);
    }
    found
}
