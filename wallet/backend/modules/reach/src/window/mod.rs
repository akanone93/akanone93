// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The window of Islamic finance (`reach.md` §3.2, §5.7).

mod books;
mod rules;

pub use books::{Period, Profit};
pub use rules::{
    Holding, LATE_ACCOUNT, Terms, TermsFault, check_products, check_terms, forbidden_in_texts,
    may_move,
};
