// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The text pack of a release (`RCH-083`). A program takes words only from a pack whose release
//! the institution has approved, whose digest is the one in the approved list and whose
//! signature holds. A missing text is taken from the parent language (`RCH-002`).

use std::collections::BTreeMap;

use aws_lc_rs::digest::{SHA256, digest};
use serde_json::{Map, Value};

use super::words::LanguageWords;
use crate::ReachError;

/// The entry of a release in the approved list (`releases` of `configuration`).
#[derive(Clone, Debug)]
pub struct Approved {
    /// The digest of the release, in small hexadecimal digits.
    pub release: String,
    /// The SHA-256 of the text pack.
    pub pack_digest: [u8; 32],
    /// The languages of the pack.
    pub languages: Vec<String>,
}

/// The platform's key that signs text packs.
pub trait PackKey {
    /// Whether this signature over these bytes is genuine.
    fn signed(&self, bytes: &[u8], signature: &[u8]) -> bool;
}

/// One text in one language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    /// In ICU `MessageFormat`.
    pub text: String,
    /// A machine translation that nobody has checked (`RCH-005`).
    pub draft: bool,
}

/// A read text pack.
#[derive(Clone, Debug, Default)]
pub struct TextPack {
    /// The digest of its release.
    pub release: String,
    /// Its languages.
    pub languages: Vec<String>,
    /// Key, then language.
    pub texts: BTreeMap<String, BTreeMap<String, Text>>,
    /// The words for a secret, for asking and for refusing of each language.
    pub words: BTreeMap<String, LanguageWords>,
}

/// A text that was found, and the language it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found<'a> {
    /// The text.
    pub text: &'a str,
    /// Its language.
    pub language: &'a str,
    /// Whether it is not in the language that was asked for.
    pub fell_back: bool,
}

const BAD: ReachError = ReachError::TextIncomplete;

/// The fields of an object that has these and no other.
fn fields<'a, const N: usize>(
    value: &'a Value,
    names: [&str; N],
) -> Result<[&'a Value; N], ReachError> {
    let object = value.as_object().filter(|o| o.len() == N).ok_or(BAD)?;
    let found = names.map(|name| object.get(name));
    if found.iter().any(Option::is_none) {
        return Err(BAD);
    }
    Ok(found.map(|value| value.unwrap_or(&Value::Null)))
}

fn object(value: &Value) -> Result<&Map<String, Value>, ReachError> {
    value.as_object().ok_or(BAD)
}

fn strings(value: &Value) -> Result<Vec<String>, ReachError> {
    let list = value.as_array().ok_or(BAD)?.iter();
    list.map(|v| v.as_str().map(str::to_owned).ok_or(BAD))
        .collect()
}

fn text(value: &Value) -> Result<Text, ReachError> {
    let [text, draft] = fields(value, ["text", "draft"])?;
    Ok(Text {
        text: text.as_str().ok_or(BAD)?.to_owned(),
        draft: draft.as_bool().ok_or(BAD)?,
    })
}

fn words(value: &Value) -> Result<LanguageWords, ReachError> {
    let [secrets, asks, negations, draft] =
        fields(value, ["secrets", "asks", "negations", "draft"])?;
    Ok(LanguageWords {
        secrets: strings(secrets)?,
        asks: strings(asks)?,
        negations: strings(negations)?,
        draft: draft.as_bool().ok_or(BAD)?,
    })
}

impl TextPack {
    /// Reads the form of a pack. It says nothing of who has made it: a program uses
    /// [`Shelf::admit`].
    ///
    /// # Errors
    /// `TextIncomplete` for any other form.
    pub fn read(bytes: &[u8]) -> Result<Self, ReachError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| BAD)?;
        let [release, languages, texts, by_language] =
            fields(&value, ["release", "languages", "texts", "words"])?;
        let mut pack = Self {
            release: release.as_str().ok_or(BAD)?.to_owned(),
            languages: strings(languages)?,
            ..Self::default()
        };
        for (key, translations) in object(texts)? {
            let translations = object(translations)?.iter();
            let translations = translations.map(|(code, v)| Ok((code.clone(), text(v)?)));
            let translations: Result<_, ReachError> = translations.collect();
            pack.texts.insert(key.clone(), translations?);
        }
        for (code, value) in object(by_language)? {
            pack.words.insert(code.clone(), words(value)?);
        }
        Ok(pack)
    }

    /// The text of a key along a chain of languages. A draft and an empty text are missing.
    ///
    /// # Errors
    /// `TextIncomplete` where no language of the chain has it: nothing is shown in its place.
    pub fn text<'a>(&'a self, key: &str, chain: &[String]) -> Result<Found<'a>, ReachError> {
        let translations = self.texts.get(key).ok_or(BAD)?;
        let found = chain.iter().enumerate().find_map(|(at, code)| {
            let (code, text) = translations.get_key_value(code)?;
            (!text.draft && !text.text.trim().is_empty()).then_some(Found {
                text: &text.text,
                language: code,
                fell_back: at > 0,
            })
        });
        found.ok_or(BAD)
    }

    /// The words of a language by which a request for a secret is known (`MSG-022`); nothing
    /// for a draft and where one of the two lists is empty, so that the language stays refused.
    #[must_use]
    pub fn words(&self, language: &str) -> Option<&LanguageWords> {
        let words = self.words.get(language)?;
        words.usable().then_some(words)
    }

    /// Whether nothing in it is a machine translation that nobody has checked.
    fn checked(&self) -> bool {
        let texts = self.texts.values().flat_map(BTreeMap::values);
        texts.map(|t| t.draft).all(|draft| !draft) && self.words.values().all(|w| !w.draft)
    }
}

/// The packs that a program may use. A pack that was admitted is never removed, so that what
/// names its release can be written again.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    packs: BTreeMap<String, TextPack>,
    last: Option<String>,
}

impl Shelf {
    /// Takes a pack of an approved release after checking digest and signature. A refused pack
    /// changes nothing.
    ///
    /// # Errors
    /// `TextIncomplete` for a pack that is not the approved one, is not signed, is of another
    /// release or other languages, or holds a draft.
    pub fn admit(
        &mut self,
        approved: &Approved,
        bytes: &[u8],
        signature: &[u8],
        key: &dyn PackKey,
    ) -> Result<(), ReachError> {
        let same = digest(&SHA256, bytes).as_ref() == approved.pack_digest;
        if !same || !key.signed(bytes, signature) {
            return Err(BAD);
        }
        let pack = TextPack::read(bytes)?;
        let as_approved = pack.release == approved.release && pack.languages == approved.languages;
        if !as_approved || !pack.checked() {
            return Err(BAD);
        }
        self.last = Some(approved.release.clone());
        self.packs.entry(approved.release.clone()).or_insert(pack);
        Ok(())
    }

    /// The pack of a release, or else the last approved one; nothing before the first.
    #[must_use]
    pub fn pack(&self, release: &str) -> Option<&TextPack> {
        let last = || self.packs.get(self.last.as_ref()?);
        self.packs.get(release).or_else(last)
    }
}

/// What the first page of a legal document says of its language (`RCH-008`): which language
/// binds, and for any other version that it is a translation.
///
/// # Errors
/// `TextIncomplete` where no language binds or a sentence is missing: no document is written.
pub fn first_page_notes(
    pack: &TextPack,
    language: &str,
    binding: &[String],
) -> Result<Vec<String>, ReachError> {
    let own = [language.to_owned()];
    if binding.is_empty() {
        return Err(BAD);
    }
    let names = binding.iter().map(|code| {
        let name = pack.text("language.name", core::slice::from_ref(code))?;
        Ok(format!("\u{2068}{}\u{2069}", name.text))
    });
    let names = names.collect::<Result<Vec<_>, ReachError>>()?.join(", ");
    let sentence = pack.text("document.bindingLanguage", &own)?.text;
    if !sentence.contains("{language}") {
        return Err(BAD);
    }
    let mut notes = vec![sentence.replace("{language}", &names)];
    if !binding.iter().any(|code| code == language) {
        notes.push(pack.text("document.translation", &own)?.text.to_owned());
    }
    Ok(notes)
}
