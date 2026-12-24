// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Direct codes (`RCH-060`): a code fills receiver and amount and leads to the confirmation
//! page, and does nothing else.

use core::fmt;

/// What a dialled code leads to.
#[derive(PartialEq, Eq)]
pub enum Dialled {
    /// The start menu.
    Menu,
    /// The confirmation page of sending to a phone.
    Confirm {
        /// The number as it was dialled.
        receiver: String,
        /// The amount in whole units of the currency.
        amount: u64,
    },
    /// The start menu with a note. Nothing of the code is kept, so nothing of it is here.
    MenuWithNote,
}

impl fmt::Debug for Dialled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Menu => "Menu",
            Self::Confirm { .. } => "Confirm",
            Self::MenuWithNote => "MenuWithNote",
        })
    }
}

fn digits(text: &str, fewest: usize, most: usize) -> bool {
    (fewest..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// Reads `*<service>#` or `*<service>*1*<phone>*<amount>#`. Every other code gives the menu
/// with a note, also one that carries a part more.
#[must_use]
pub fn dialled(code: &str, service: &str) -> Dialled {
    let inner = code.strip_prefix('*').and_then(|c| c.strip_suffix('#'));
    let Some(inner) = inner else {
        return Dialled::MenuWithNote;
    };
    let parts: Vec<&str> = inner.split('*').collect();
    match parts.as_slice() {
        [own] if *own == service => Dialled::Menu,
        [own, "1", receiver, amount]
            if *own == service
                && digits(receiver, 7, 15)
                && digits(amount, 1, 12)
                && !amount.starts_with('0') =>
        {
            amount
                .parse()
                .map_or(Dialled::MenuWithNote, |amount| Dialled::Confirm {
                    receiver: (*receiver).to_owned(),
                    amount,
                })
        }
        _ => Dialled::MenuWithNote,
    }
}
