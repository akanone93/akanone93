// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The texts of a release outside the app: the text pack (`reach.md` §2.3), the check before a
//! release is approved, and ICU `MessageFormat` as far as the check needs it.

mod check;
mod message;
mod pack;
mod words;

pub use check::{Needed, TextFault, TextFinding, check_pack};
pub use message::{Kind, places};
pub use pack::{Approved, Found, PackKey, Shelf, Text, TextPack, first_page_notes};
pub use words::{LanguageWords, draft_words};
