// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules of the pages of USSD (`reach.md` §15). Nothing here sees a PIN: the digits are
//! typed on the operator's line and sealed by the USSD gateway, a program of the platform
//! (`PLT-087`, `PLT-088`). What stands here says what a page may hold and how long it may be.

mod alphabet;
mod dial;
mod menu;
mod privacy;
mod release;
mod secret;
mod session;
mod warning;

pub use alphabet::{Alphabet, alphabet, fits, is_clean, units};
pub use dial::{Dialled, dialled};
pub use menu::{
    ListPage, MAX_CHOICES, MORE, Menu, MenuWords, Numbers, UNUSED_DAYS, cost_note, list_page,
    next_numbers, write_menu,
};
pub use privacy::{
    AfterWrongPin, BeforePin, OutcomeWords, PageKind, PinFor, PinReport, PrivatePages,
    after_wrong_pin, fill_before_pin, not_enabled_page, pin_needed, result_page,
};
pub use release::{Finding, Language, MenuText, SecretText, check_release};
pub use secret::{ActWords, PageWords, SecretPage, asks_for_pin, secret_page};
pub use session::{
    Answered, Interrupted, NEAR_LIMIT_MS, Resume, Return, Times, answered, resume, step_key,
};
pub use warning::{
    BeforeConfirm, Warned, WarningWords, before_confirm, warning_answer, warning_page,
};
