// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The question of a warning, a step of its own before the PIN (`TRS-047`). Whether a warning
//! holds is said by `trust`; the answer goes to `trust.AnswerWarning`.

use super::menu::{Menu, MenuWords, write_menu};
use super::secret::PageWords;
use crate::ReachError;

/// "Stop" is the first choice, in every language and for every warning.
const STOP: u8 = 1;
const GO_ON: u8 = 2;

/// The words of the two choices in one language.
#[derive(Clone, Debug)]
pub struct WarningWords {
    /// For the choice 1.
    pub stop: String,
    /// For the choice 2.
    pub go_on: String,
}

/// What is known of the warning of one quote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warned {
    /// `trust` says that none holds.
    None,
    /// One holds and has no answer yet.
    Open,
    /// The person went on after reading it.
    WentOn,
    /// The person stopped.
    Stopped,
}

/// What comes after the last input of a payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeforeConfirm {
    /// Page `W`.
    Warning,
    /// The page with the PIN.
    Confirm,
    /// The session ends and nothing is sent.
    End,
}

/// The step before the PIN. `None` is a warning of which nobody can say whether it holds: then
/// there is no page with a PIN.
#[must_use]
pub const fn before_confirm(warned: Option<Warned>) -> BeforeConfirm {
    match warned {
        Some(Warned::None | Warned::WentOn) => BeforeConfirm::Confirm,
        Some(Warned::Open) => BeforeConfirm::Warning,
        Some(Warned::Stopped) | None => BeforeConfirm::End,
    }
}

/// Page `W`.
///
/// # Errors
/// As [`write_menu`]; `TextIncomplete` for a warning without words, which is never left out.
pub fn warning_page(
    warning: &str,
    choices: &WarningWords,
    words: &MenuWords,
    pin: &PageWords,
) -> Result<String, ReachError> {
    if warning.trim().is_empty() {
        return Err(ReachError::TextIncomplete);
    }
    let menu = Menu {
        body: warning,
        choices: &[(STOP, &choices.stop), (GO_ON, &choices.go_on)],
        more: false,
        notes: &[],
    };
    write_menu(&menu, words, pin)
}

/// The answer to page `W`. Going back, to the start and every other input change nothing: the
/// question stays open.
#[must_use]
pub fn warning_answer(input: &str) -> Warned {
    match input.parse() {
        Ok(STOP) if input == "1" => Warned::Stopped,
        Ok(GO_ON) if input == "2" => Warned::WentOn,
        _ => Warned::Open,
    }
}
