// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The tests of the part `api`, with the simulator of the platform.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_wrap,
    clippy::similar_names,
    clippy::unused_async_trait_impl,
    clippy::single_match_else,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    reason = "tests may stop, count and build bytes"
)]

mod assertion;
mod connect;
mod contract;
mod keys;
mod protections;
mod sealed;
mod second;
mod stage;
