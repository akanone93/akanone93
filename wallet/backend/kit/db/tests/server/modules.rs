// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two sample modules as the shared crates see them.
#![allow(dead_code, reason = "not every shared crate needs both modules")]

kit_db::module!(
    /// The first module.
    pub(crate) Sample = "sample"
);
kit_db::module!(
    /// The second module.
    pub(crate) Other = "other"
);
