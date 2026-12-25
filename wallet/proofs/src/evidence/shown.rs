// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a person has seen: the release of the plugin, the language and the lines.

use alloc::borrow::ToOwned as _;
use alloc::string::String;
use alloc::vec::Vec;

use crate::members::{INSIDE, Members as _};
use crate::words::{Hash, Text, Word};
use crate::{Object, Refusal};

/// The longest accepted form, in bytes.
const MAX_BYTES: usize = 1024;

/// A language as a tag of BCP 47: groups of 1 to 8 letters and digits with hyphens between them,
/// the first of 2 to 8 small letters, 35 characters at most.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Language(String);

impl Word for Language {
    fn guess(text: &str) -> Option<Self> {
        let first = text.split('-').next()?;
        let fits = text.len() <= 35
            && first.len() >= 2
            && first.bytes().all(|letter| letter.is_ascii_lowercase())
            && text.split('-').all(|group| {
                (1..=8).contains(&group.len())
                    && group.bytes().all(|letter| letter.is_ascii_alphanumeric())
            });
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

members! {
    /// The member `shown` of an evidence. No part of the cell computes the lines; their hash
    /// proves later what the person has read.
    pub struct Shown {
        /// Digest of the release of the plugin.
        "release" release: Text,
        /// The language.
        "language" language: Language,
        /// Hash of the lines, on USSD of the text that was sent.
        "lines" lines: Hash,
    }
}

impl Shown {
    /// The canonical bytes.
    ///
    /// # Errors
    /// [`Refusal::Size`] if they are longer than a reader accepts.
    pub fn write(&self) -> Result<String, Refusal> {
        let mut object = Object::new();
        self.put(&mut object, INSIDE)?;
        let text = object.write();
        if text.len() > MAX_BYTES {
            return Err(Refusal::Size);
        }
        Ok(text)
    }

    /// Reads the canonical bytes and refuses every other form.
    ///
    /// # Errors
    /// [`Refusal::Size`], [`Refusal::Form`] or [`Refusal::Content`].
    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        let mut object = Object::read(bytes, MAX_BYTES)?;
        let shown = Self::take(&mut object, INSIDE)?;
        object.finish()?;
        Ok(shown)
    }
}

/// A release of a plugin that the institution has approved.
#[derive(Clone, PartialEq, Eq)]
pub struct Release {
    /// Its digest.
    pub digest: Text,
    /// The languages that it has.
    pub languages: Vec<Language>,
}

/// The checking part's own copy of the approved releases. It holds none that is stopped: the
/// part takes such a release out. An empty list allows nothing.
#[derive(Clone, Default)]
pub struct Releases(Vec<Release>);

impl Releases {
    /// Refuses two entries for one release.
    ///
    /// # Errors
    /// [`Refusal::Release`].
    pub fn new(releases: Vec<Release>) -> Result<Self, Refusal> {
        let mut known = Self::default();
        for release in releases {
            if known.0.iter().any(|other| other.digest == release.digest) {
                return Err(Refusal::Release);
            }
            known.0.push(release);
        }
        Ok(known)
    }

    /// Whether the release stands here and has the language.
    pub(super) fn allow(&self, shown: &Shown) -> bool {
        self.0.iter().any(|release| {
            release.digest == shown.release && release.languages.contains(&shown.language)
        })
    }
}
