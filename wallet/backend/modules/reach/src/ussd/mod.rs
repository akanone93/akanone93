// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules of the pages of USSD (`reach.md` §15). Nothing here sees a PIN: the digits are
//! typed on the operator's line and sealed by the USSD gateway, a program of the platform
//! (`PLT-087`, `PLT-088`). What stands here says what a page may hold and how long it may be.

mod alphabet;
mod secret;

pub use alphabet::{Alphabet, alphabet, fits, is_clean, units};
pub use secret::{ActWords, PageWords, SecretPage, asks_for_pin, secret_page};
