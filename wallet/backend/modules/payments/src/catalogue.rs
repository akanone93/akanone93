// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The catalogue (PMT-001 to PMT-006): import, checks of documents, search and state.

mod check;
mod import;
mod show;

pub use check::check_biller;
