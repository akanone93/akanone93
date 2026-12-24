// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The page with a secret, written from the content and the words of an approved text pack, as
//! `proofs.md` §2.5 says. The gateway writes it this way and compares; the check of a release
//! writes it with the longest values.

use std::collections::BTreeMap;

use core::fmt;
use proofs::{Content, RowValue, Word as _};

use super::alphabet::{alphabet, is_clean, units};
use crate::ReachError;

/// The words of one act.
#[derive(Clone, Default, Debug)]
pub struct ActWords {
    /// What stands before the rows; may be empty.
    pub title: String,
    /// The request for the PIN, the end of the page.
    pub ask: String,
}

/// The words of one language of one release. A translation holds only the words beside a
/// value, never the value.
#[derive(Clone, Default, Debug)]
pub struct PageWords {
    /// By the code of the act.
    pub acts: BTreeMap<String, ActWords>,
    /// By the key of a row: a text with `{v}` exactly once.
    pub labels: BTreeMap<String, String>,
    /// The words of a code, by `<row key>.<code>`.
    pub codes: BTreeMap<String, String>,
    /// The choice that leads to the second page.
    pub more: String,
    /// The words that ask for a PIN; a page without a content must hold none.
    pub pin_words: Vec<String>,
}

/// One or two pages. It holds amounts, numbers and masked names, so it cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretPage {
    pages: Vec<String>,
}

impl SecretPage {
    /// The pages in their order; the last one asks for the PIN.
    #[must_use]
    pub fn pages(&self) -> &[String] {
        &self.pages
    }

    /// The text whose hash the member `shown` of the evidence holds.
    #[must_use]
    pub fn shown(&self) -> String {
        self.pages.join("\n")
    }
}

impl fmt::Debug for SecretPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretPage({} pages)", self.pages.len())
    }
}

/// Writes the page of a content.
///
/// # Errors
/// `TextIncomplete` if a word is missing or its place is wrong, `UssdNotAvailable` if the text
/// does not fit on two pages or a value could forge a page.
pub fn secret_page(content: &Content, words: &PageWords) -> Result<SecretPage, ReachError> {
    let rows = content.rows().iter().map(|row| {
        let key = row.key().write();
        let shown = match row.value() {
            RowValue::Code(code) => words
                .codes
                .get(&format!("{key}.{}", code.write()))
                .ok_or(ReachError::TextIncomplete)?
                .clone(),
            value => value.write().replace('•', "*"),
        };
        labelled(words, &key, &shown)
    });
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    lay_out(words, &content.act().write(), &rows)
}

/// The label of a row around its value.
pub(super) fn labelled(words: &PageWords, key: &str, value: &str) -> Result<String, ReachError> {
    let label = words.labels.get(key).ok_or(ReachError::TextIncomplete)?;
    around(label, value)
}

/// A translated text with `{v}` exactly once around a value.
pub(super) fn around(text: &str, value: &str) -> Result<String, ReachError> {
    let mut parts = text.split("{v}");
    let (Some(before), Some(after), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(ReachError::TextIncomplete);
    };
    if !is_clean(value) {
        return Err(ReachError::UssdNotAvailable);
    }
    Ok(format!("{before}{value}{after}"))
}

fn joined(parts: &[&str]) -> String {
    let full = parts.iter().filter(|part| !part.is_empty());
    full.copied().collect::<Vec<_>>().join(" ")
}

/// Puts title, rows and request on one page, or divides them between two rows, as late as the
/// first page allows.
pub(super) fn lay_out(
    words: &PageWords,
    act: &str,
    rows: &[String],
) -> Result<SecretPage, ReachError> {
    let act = words.acts.get(act).ok_or(ReachError::TextIncomplete)?;
    let (title, ask) = (act.title.as_str(), act.ask.as_str());
    let mut parts = vec![title];
    parts.extend(rows.iter().map(String::as_str));
    parts.push(ask);
    if ask.is_empty() || !parts.iter().all(|part| is_clean(part)) || !is_clean(&words.more) {
        return Err(ReachError::TextIncomplete);
    }
    let whole = joined(&parts);
    // One character outside GSM-7 anywhere sends every page in UCS-2.
    let set = alphabet(&format!("{whole}{}", words.more));
    let fits = |text: &str| units(text, set) <= set.limit();
    if fits(&whole) {
        return Ok(SecretPage { pages: vec![whole] });
    }
    for taken in (1..rows.len()).rev() {
        // The title and `taken` rows stand first.
        let Some((first, second)) = taken.checked_add(1).and_then(|n| parts.split_at_checked(n))
        else {
            break;
        };
        let first = joined(&[&joined(first), &words.more]);
        if fits(&first) {
            let second = joined(second);
            return if fits(&second) {
                Ok(SecretPage {
                    pages: vec![first, second],
                })
            } else {
                Err(ReachError::UssdNotAvailable)
            };
        }
    }
    Err(ReachError::UssdNotAvailable)
}

/// Whether a page that the platform wrote without a content asks for a PIN, or could hide that
/// it does (`PLT-087`). Without words for a PIN nothing can be told, so every page does.
#[must_use]
pub fn asks_for_pin(page: &str, words: &PageWords) -> bool {
    if words.pin_words.is_empty() || !page.split('\n').all(is_clean) {
        return true;
    }
    let lower = page.to_lowercase();
    // "P I N" and "P.I.N" are read as one word.
    let mut runs: Vec<String> = Vec::new();
    let mut spelled = String::new();
    for run in lower.split(|c: char| !c.is_alphanumeric()) {
        if run.chars().count() == 1 {
            spelled.push_str(run);
        } else if !run.is_empty() {
            runs.push(core::mem::take(&mut spelled));
            runs.push(run.to_owned());
        }
    }
    runs.push(spelled);
    words.pin_words.iter().any(|word| {
        let word = word.to_lowercase();
        if word.is_ascii() {
            runs.iter()
                .any(|r| r.starts_with(&word) || r.ends_with(&word))
        } else {
            // Scripts without spaces between words.
            lower.contains(&word)
        }
    })
}
