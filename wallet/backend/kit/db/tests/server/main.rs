// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests against a real PostgreSQL server in a container of its own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests may stop"
)]

mod causes;
mod faults;
mod harness;
mod history;
mod installed;
mod migrations;
mod modules;
mod proofs;
mod queries;
mod repeats;
mod sample;
mod transactions;
mod workspace;
