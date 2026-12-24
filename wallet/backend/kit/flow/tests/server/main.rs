// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Flows against a real PostgreSQL server.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests may stop"
)]

mod comparison;
#[path = "../../../db/tests/server/harness.rs"]
#[allow(dead_code, reason = "shared with the tests of other crates")]
mod harness;
#[path = "../../../db/tests/server/modules.rs"]
mod modules;
mod sample;
mod steps;
