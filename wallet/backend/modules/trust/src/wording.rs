// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of the texts of warnings before they are released (`TRS-044`, `TRS-046`).

use kit_contract::{Language, Token};

/// The words and phrases that a warning in one language must not hold. The text pack gives
/// them; a kind of them left empty is not known, and nothing is released.
#[derive(Clone, Debug)]
pub struct ForbiddenWords {
    /// Names of persons, institutions and products.
    pub names: Vec<String>,
    /// Words that blame the person.
    pub blame: Vec<String>,
    /// Words that mention rules or lists.
    pub rules: Vec<String>,
    /// Words that promise that a payment is safe or was checked.
    pub promises: Vec<String>,
}

/// The text of one warning in one language.
#[derive(Clone, Debug)]
pub struct WarningWording {
    /// The language.
    pub language: Language,
    /// The words.
    pub text: String,
    /// The recording that reads it aloud.
    pub audio: Option<Token>,
}

/// Why a text is not released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordingFault {
    /// An active language has no text.
    Missing(Language),
    /// The text cannot be read aloud.
    NoAudio(Language),
    /// The forbidden words of the language are not known.
    NoWords(Language),
    /// A name stands in it.
    Name(Language),
    /// It blames the person.
    Blame(Language),
    /// It mentions rules or lists.
    Rules(Language),
    /// It promises safety or a check.
    Promise(Language),
}

/// The words of a text in one case, each between blanks, so that only whole words match.
fn spaced(text: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    format!(" {} ", words.join(" "))
}

/// The fault that a list of words stands for.
type Kind = fn(Language) -> WordingFault;

fn judge(wording: &WarningWording, words: &ForbiddenWords, faults: &mut Vec<WordingFault>) {
    let text = spaced(&wording.text);
    let holds = |list: &[String]| list.iter().any(|w| text.contains(&spaced(w)));
    let kinds: [(&[String], Kind); 4] = [
        (&words.names, WordingFault::Name),
        (&words.blame, WordingFault::Blame),
        (&words.rules, WordingFault::Rules),
        (&words.promises, WordingFault::Promise),
    ];
    if kinds.iter().any(|(list, _)| list.is_empty()) {
        faults.push(WordingFault::NoWords(wording.language.clone()));
    }
    for (list, fault) in kinds {
        if holds(list) {
            faults.push(fault(wording.language.clone()));
        }
    }
}

/// Everything that keeps the texts of one warning from a release; nothing means they may be
/// released. `active` are the languages of the institution.
#[must_use]
pub fn check_warning_texts(
    active: &[Language],
    wordings: &[WarningWording],
    words: impl Fn(&Language) -> Option<ForbiddenWords>,
) -> Vec<WordingFault> {
    let mut faults = Vec::new();
    for language in active {
        if !wordings.iter().any(|w| &w.language == language) {
            faults.push(WordingFault::Missing(language.clone()));
        }
    }
    for wording in wordings {
        if wording.text.trim().is_empty() {
            faults.push(WordingFault::Missing(wording.language.clone()));
        }
        if wording.audio.is_none() {
            faults.push(WordingFault::NoAudio(wording.language.clone()));
        }
        match words(&wording.language) {
            Some(words) => judge(wording, &words, &mut faults),
            None => faults.push(WordingFault::NoWords(wording.language.clone())),
        }
    }
    faults
}

/// The language in which a warning is shown: the asked one where its text exists, else the
/// first language of the institution that has it, never none while one has.
#[must_use]
pub fn warning_language<'a>(
    asked: &Language,
    active: &'a [Language],
    written: &'a [Language],
) -> Option<&'a Language> {
    let has = |wanted: &Language| written.iter().find(|w| *w == wanted);
    has(asked).or_else(|| active.iter().find_map(has))
}
