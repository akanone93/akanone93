// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The frame of a program: configuration and connections, attacked.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::similar_names,
    clippy::format_collect,
    clippy::type_complexity,
    clippy::unused_async_trait_impl,
    reason = "attacks and fixtures: a test stops at the first thing that is not as expected"
)]

mod approvals;
mod attack;
mod authority;
mod config;
mod connections;
mod inside;
mod lists;
#[path = "../../../request/tests/support/mod.rs"]
mod passes;
mod permits;
mod relay;
mod rights;
mod signing;
mod staffed;
mod transaction;
