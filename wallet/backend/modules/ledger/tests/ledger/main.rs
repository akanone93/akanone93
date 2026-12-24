// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ledger on a real database.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests may stop"
)]

mod accounts;
mod busy;
mod concurrent;
mod holds;
mod interface;
mod model;
mod posting;
mod reading;
mod tables;
mod together;
mod world;
