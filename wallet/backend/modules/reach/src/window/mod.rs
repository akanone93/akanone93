// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The window of Islamic finance (`reach.md` §3.2, §5.7).

mod books;
mod membership;
mod ports;
mod report;
mod rules;

pub use books::{Period, Profit};
pub(crate) use membership::{leave, switch, window_of};
pub use ports::{Asked, Portfolio};
pub use rules::{
    Holding, LATE_ACCOUNT, Terms, TermsFault, check_approvals, check_products, check_terms,
    forbidden_in_texts, may_move,
};
