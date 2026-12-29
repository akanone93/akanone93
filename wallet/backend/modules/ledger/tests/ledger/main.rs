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
mod days;
mod holds;
mod interface;
mod keys;
mod model;
mod posting;
mod proof;
mod reading;
mod seal;
mod storage;
mod tables;
mod together;
mod world;
