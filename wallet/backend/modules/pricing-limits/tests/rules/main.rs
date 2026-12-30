// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests of the pure part: no database and no clock.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests may stop"
)]

mod commission;
mod country;
mod country_edges;
mod document;
mod edges;
mod exchange;
mod fees;
mod limits;
mod nights;
mod price;
mod share_edges;
mod support;
mod trial;
