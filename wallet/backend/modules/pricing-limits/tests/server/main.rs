// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests of the stored part against a real server, with the roles of production.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    reason = "tests may stop"
)]

mod commission;
mod harness;
mod limits;
mod limits_database;
mod module;
mod personal;
mod queries;
mod races;
mod rates;
#[path = "../rules/support.rs"]
#[allow(dead_code, reason = "the tests without a database use the rest")]
mod support;
mod work;
