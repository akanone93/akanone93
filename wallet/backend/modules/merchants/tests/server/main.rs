// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::unused_async_trait_impl,
    reason = "a test may stop at a broken answer"
)]

mod coming;
mod door;
mod help;
mod interface;
mod online;
mod outside;
mod papers;
mod people;
mod refunds;
mod seed;
mod selling;
mod stage;
mod standing;
mod stops;
mod tables;
mod world;
