// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The story of a transfer with the real modules around `transfers`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::unused_async_trait_impl,
    clippy::type_complexity,
    dead_code,
    reason = "a test may stop; its keys and stand-ins are its own"
)]

#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;
#[path = "../../../../../guard/pin/tests/support/keys.rs"]
mod keys;
#[path = "../../../../../guard/pin/tests/support/seal.rs"]
mod seal;

#[path = "../../../payment/tests/story/checks.rs"]
mod checks;
#[path = "../../../payment/tests/story/customer.rs"]
mod customer;
mod entering;
#[path = "../../../payment/tests/story/join.rs"]
mod join;
#[path = "../../../payment/tests/story/outside.rs"]
mod of_payment;
/// What the world names from `outside`, with a guard of mandates that answers.
mod outside {
    pub(crate) use crate::entering::Silent;
    pub(crate) use crate::of_payment::*;
}
#[path = "../../../payment/tests/story/phone.rs"]
mod phone;
#[path = "../../../payment/tests/story/pinside.rs"]
mod pinside;
#[path = "../../../payment/tests/story/release.rs"]
mod release;
#[path = "../../../payment/tests/story/world.rs"]
mod world;

mod asks;
mod back;
mod foreign;
mod news;
mod pay;
mod schedule;
mod send;
mod stage;
