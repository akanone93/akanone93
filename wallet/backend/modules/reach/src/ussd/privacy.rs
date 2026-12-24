// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a page may show before a PIN, what the PIN of a private page opens (`RCH-061`), and
//! the pages after a wrong PIN (`RCH-062`), after a result (`RCH-059`) and without access
//! (`RCH-064`). No attempt is counted here.

use std::collections::BTreeMap;

use super::alphabet::{fits, is_clean};
use super::release::filled;
use super::secret::{PageWords, around, asks_for_pin};
use crate::ReachError;

/// A value of a person that may stand on a page before any PIN. There is no way to make one
/// for a full name, a balance, a history or an identity number.
#[derive(Clone, PartialEq, Eq)]
pub struct BeforePin(String);

impl BeforePin {
    /// A masked name: every word shows at most its first two characters before the mask.
    #[must_use]
    pub fn masked_name(name: &str) -> Option<Self> {
        let masked = |word: &str| {
            let shown = word.strip_suffix('*').or_else(|| word.strip_suffix('•'));
            shown.is_some_and(|shown| (1..=2).contains(&shown.chars().count()))
        };
        let whole = !name.is_empty() && is_clean(name) && name.split(' ').all(masked);
        whole.then(|| Self(name.to_owned()))
    }

    /// The number or account to which the person is about to pay.
    #[must_use]
    pub fn destination(number: &str) -> Option<Self> {
        let body = number.strip_prefix('+').unwrap_or(number);
        let whole = (5..=34).contains(&body.len())
            && body.bytes().all(|b| b.is_ascii_alphanumeric())
            && body.bytes().any(|b| b.is_ascii_digit());
        whole.then(|| Self(number.to_owned()))
    }

    /// The last four digits of a card.
    #[must_use]
    pub fn card_last_four(digits: &str) -> Option<Self> {
        let four = digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit());
        four.then(|| Self(digits.to_owned()))
    }
}

/// Puts the values of a page before the PIN into its text.
///
/// # Errors
/// `TextIncomplete` for a place without a value.
pub fn fill_before_pin(text: &str, values: &[(&str, &BeforePin)]) -> Result<String, ReachError> {
    let values: BTreeMap<String, String> = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.0.clone()))
        .collect();
    filled(text, &values)
}

/// The private pages of a session. The right PIN of a private page opens them for that session
/// and for nothing else; it approves nothing.
#[derive(Clone, Default, Debug)]
pub struct PrivatePages(Option<String>);

impl PrivatePages {
    /// Notes that the PIN of a private page was right in this session.
    pub fn opened(&mut self, session: &str) {
        self.0 = Some(session.to_owned());
    }

    /// Whether private pages are open in this session.
    #[must_use]
    pub fn shows(&self, session: &str) -> bool {
        self.0.as_deref() == Some(session)
    }
}

/// What a page needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageKind {
    /// Nothing.
    Open,
    /// It shows private data.
    Private,
    /// It ends a payment, a payer code, a change or a loan offer.
    Confirmation,
}

/// What a PIN is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinFor {
    /// To show private pages.
    View,
    /// To confirm this one action.
    Approval,
}

/// The PIN that stands before a page, if any. A confirmation asks every time, whatever was
/// opened before.
#[must_use]
pub fn pin_needed(kind: PageKind, private: &PrivatePages, session: &str) -> Option<PinFor> {
    match kind {
        PageKind::Open => None,
        PageKind::Private => (!private.shows(session)).then_some(PinFor::View),
        PageKind::Confirmation => Some(PinFor::Approval),
    }
}

/// The words of the pages after a call, in one language.
#[derive(Clone, Default, Debug)]
pub struct OutcomeWords {
    /// After a wrong PIN, with `{v}` for the attempts left.
    pub wrong: String,
    /// When the PIN is locked: the way to recover.
    pub recover: String,
    /// When nobody can say what came of it.
    pub unknown: String,
    /// The result, with `{v}` for the reference.
    pub done: String,
    /// USSD is not allowed or not switched on: how to switch it on.
    pub not_enabled: String,
}

/// A page without a content: one clean text that fits and asks for no PIN.
fn plain(text: String, pin: &PageWords) -> Result<String, ReachError> {
    if text.is_empty() {
        return Err(ReachError::TextIncomplete);
    }
    if !is_clean(&text) || asks_for_pin(&text, pin) {
        return Err(ReachError::UssdNotAvailable);
    }
    if !fits(&text) {
        return Err(ReachError::MenuTooLong);
    }
    Ok(text)
}

/// What `identity` says about a PIN that was not right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinReport {
    /// Wrong, with attempts left.
    Wrong {
        /// As `identity` counts them.
        attempts_left: u32,
    },
    /// The PIN is locked.
    Locked,
}

/// What follows a PIN that was not right.
#[derive(Clone, PartialEq, Eq)]
pub enum AfterWrongPin {
    /// This page, then the page with a content once more.
    AskAgain(String),
    /// This page, and the session ends.
    End(String),
}

/// The page after a PIN that was not right. `None` is no clear report: the session ends.
///
/// # Errors
/// As a page: a word is missing, does not fit or asks for a PIN.
pub fn after_wrong_pin(
    report: Option<PinReport>,
    words: &OutcomeWords,
    pin: &PageWords,
) -> Result<AfterWrongPin, ReachError> {
    match report {
        Some(PinReport::Wrong { attempts_left }) if attempts_left > 0 => {
            let text = around(&words.wrong, &attempts_left.to_string())?;
            plain(text, pin).map(AfterWrongPin::AskAgain)
        }
        Some(_) => plain(words.recover.clone(), pin).map(AfterWrongPin::End),
        None => plain(words.unknown.clone(), pin).map(AfterWrongPin::End),
    }
}

/// The page of a result; it carries the reference.
///
/// # Errors
/// As a page; `TextIncomplete` also for an empty reference.
pub fn result_page(
    reference: &str,
    words: &OutcomeWords,
    pin: &PageWords,
) -> Result<String, ReachError> {
    if reference.is_empty() {
        return Err(ReachError::TextIncomplete);
    }
    plain(around(&words.done, reference)?, pin)
}

/// The page of a number that may not use USSD: how to switch it on.
///
/// # Errors
/// As a page.
pub fn not_enabled_page(words: &OutcomeWords, pin: &PageWords) -> Result<String, ReachError> {
    plain(words.not_enabled.clone(), pin)
}
