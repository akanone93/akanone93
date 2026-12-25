// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine on a real database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may stop"
)]

mod canonical;
mod checks;
mod crash;
mod ended;
mod flows;
mod joint;
mod kill;
mod mandates;
mod model;
mod outside;
mod pins;
mod reads;
mod refusals;
mod second;
mod states;
mod store;
mod world;
