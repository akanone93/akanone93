// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test may stop at a broken answer"
)]

mod assisted;
mod attacks;
mod behaviour;
mod cash_in;
mod cash_out;
mod door;
mod ending;
mod finder;
mod flow;
mod interface;
mod outage;
mod outside;
mod payout;
mod preparation;
mod rebalance;
mod seed;
mod served;
mod shifts;
mod stage;
mod stops;
mod stops_more;
mod stops_run;
mod sums;
mod tables;
mod upkeep;
mod world;
