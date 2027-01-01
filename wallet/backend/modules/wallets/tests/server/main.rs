// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets on a real database.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests may stop"
)]

mod bank;
mod connected;
mod endings;
mod estates;
mod first;
mod interface;
mod leaving;
mod leftover;
mod modes;
mod money;
mod numbers;
mod opening;
mod pack;
mod passes;
mod provider;
mod replacement;
mod rules;
mod safeguarding;
mod stage;
mod statements;
mod unclaimed;
mod world;
