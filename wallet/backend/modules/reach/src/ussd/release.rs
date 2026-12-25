// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a release: every page in every language with the longest values (`RCH-051`).

use std::collections::BTreeMap;

use proofs::Content;

use super::menu::{Menu, MenuWords, cost_note, write_menu};
use super::secret::{PageWords, secret_page};
use crate::ReachError;

/// Everything that one language of a release brings.
#[derive(Clone, Default, Debug)]
pub struct Language {
    /// Its code.
    pub code: String,
    /// The words of pages with a content, and the words for a PIN.
    pub pages: PageWords,
    /// The words of menu pages.
    pub menu: MenuWords,
    /// The texts of menu pages by key; a `{name}` stands for a value.
    pub texts: BTreeMap<String, String>,
}

/// A menu page of a release, by the keys of its texts.
#[derive(Clone, Copy, Debug)]
pub struct MenuText<'a> {
    /// Its path.
    pub path: &'a str,
    /// The key of its text.
    pub body: &'a str,
    /// Number and key of each choice.
    pub choices: &'a [(u8, &'a str)],
    /// Whether it shows more.
    pub more: bool,
    /// Whether it opens a session and says the cost.
    pub first: bool,
}

/// A page with a content, filled with the longest values.
#[derive(Clone, Copy)]
pub struct SecretText<'a> {
    /// Its path.
    pub path: &'a str,
    /// The content with the longest values.
    pub content: &'a Content,
}

/// A page that a release must not have.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    /// The language.
    pub language: String,
    /// The path of the page.
    pub path: String,
    /// `MenuTooLong`, or what is missing.
    pub why: ReachError,
}

/// Puts the longest value in the place of each `{name}`, in one pass.
pub(super) fn filled(text: &str, longest: &BTreeMap<String, String>) -> Result<String, ReachError> {
    let mut parts = text.split('{');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}').ok_or(ReachError::TextIncomplete)?;
        out.push_str(longest.get(name).ok_or(ReachError::TextIncomplete)?);
        out.push_str(rest);
    }
    Ok(out)
}

fn menu_page(
    page: &MenuText<'_>,
    language: &Language,
    longest: &BTreeMap<String, String>,
) -> Result<(), ReachError> {
    let text = |key: &str| {
        let text = language.texts.get(key).ok_or(ReachError::TextIncomplete)?;
        filled(text, longest)
    };
    let body = text(page.body)?;
    let labels = page.choices.iter().map(|(n, key)| Ok((*n, text(key)?)));
    let labels = labels.collect::<Result<Vec<_>, ReachError>>()?;
    let choices: Vec<_> = labels.iter().map(|(n, l)| (*n, l.as_str())).collect();
    // Every page can be the one near the limit, so each has room for how to go on.
    let mut notes = vec![language.menu.near_limit.clone()];
    if page.first {
        let cost = longest.get("cost").ok_or(ReachError::TextIncomplete)?;
        notes.extend(cost_note(Some(cost), &language.menu)?);
    }
    if notes.iter().any(String::is_empty) {
        return Err(ReachError::TextIncomplete);
    }
    let notes: Vec<_> = notes.iter().map(String::as_str).collect();
    let menu = Menu {
        body: &body,
        choices: &choices,
        more: page.more,
        notes: &notes,
    };
    write_menu(&menu, &language.menu, &language.pages).map(drop)
}

/// Checks every page in every language. A release passes only with an empty list.
///
/// A page that does not fit, has too many choices or asks for a PIN without a content gives
/// `MenuTooLong` (`WLT-2470`).
#[must_use]
pub fn check_release(
    menus: &[MenuText<'_>],
    secrets: &[SecretText<'_>],
    languages: &[Language],
    longest: &BTreeMap<String, String>,
) -> Vec<Finding> {
    let finding = |language: &str, path: &str, why| Finding {
        language: language.to_owned(),
        path: path.to_owned(),
        why,
    };
    if languages.is_empty() {
        return vec![finding("", "", ReachError::TextIncomplete)];
    }
    let mut found = Vec::new();
    for language in languages {
        let ordinary = menus
            .iter()
            .map(|page| (page.path, menu_page(page, language, longest)));
        let with_content = secrets.iter().map(|page| {
            let written = secret_page(page.content, &language.pages);
            (page.path, written.map(drop))
        });
        for (path, outcome) in ordinary.chain(with_content) {
            let why = match outcome {
                Ok(()) => continue,
                Err(ReachError::TextIncomplete) => ReachError::TextIncomplete,
                Err(_) => ReachError::MenuTooLong,
            };
            found.push(finding(&language.code, path, why));
        }
    }
    found
}
