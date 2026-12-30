// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Parties on a real database.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests may stop"
)]

mod care;
mod changes;
mod merge;
mod organisations;
mod phones;
mod private;
mod reading;
mod register;
mod relations;
mod secrets;
mod upkeep;
mod world;
