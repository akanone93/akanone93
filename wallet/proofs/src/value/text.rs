// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Names and texts of people.

use alloc::borrow::ToOwned as _;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::letters::is_plain;
use crate::words::Word;

/// How many characters of the name of a place a page on USSD shows.
const SHORT: usize = 20;

/// Name of a person, shop or thing as it was given: 1 to 200 characters. Refuses control
/// characters, line breaks, characters that change the direction of writing, and every text that
/// this library cannot prove to be in the Unicode form NFC. It cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    /// The name itself, for comparing with what the receiver knows.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of a person for a page on USSD: of each word the first two characters.
    pub(crate) fn masked(&self) -> Self {
        let word = |word: &str| {
            if word.is_empty() {
                return String::new();
            }
            let start: String = word.chars().take(2).collect();
            format!("{start}\u{2022}")
        };
        Self(self.0.split(' ').map(word).collect::<Vec<_>>().join(" "))
    }

    /// The name of a shop or another place for a page on USSD: its first 20 characters.
    pub(crate) fn shortened(&self) -> Self {
        let start: String = self.0.chars().take(SHORT).collect();
        if start.len() == self.0.len() {
            Self(start)
        } else {
            Self(format!("{start}*"))
        }
    }
}

impl Word for Name {
    fn guess(text: &str) -> Option<Self> {
        is_plain(text, 200).then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// Another value that a person compares as it is: 1 to 140 characters, with the rules of
/// [`Name`]. It cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Line(String);

impl Line {
    /// The text itself, for comparing with what the receiver knows.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Word for Line {
    fn guess(text: &str) -> Option<Self> {
        is_plain(text, 140).then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}
