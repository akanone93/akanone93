// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first complete payment: the real modules over a real database and the real PIN service
//! over its own. Only the hardware of phones and staff keys, the sender of messages and the
//! outside parts that this build does not have (see `outside.rs`) are stand-ins.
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
    reason = "a test may stop; its keys and stand-ins are its own"
)]

#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;
#[path = "../../../../../guard/pin/tests/support/keys.rs"]
mod keys;
#[path = "../../../../../guard/pin/tests/support/seal.rs"]
mod seal;

mod checks;
mod customer;
mod faults;
mod join;
mod load;
mod names;
mod outside;
mod phone;
mod pinside;
mod release;
mod story;
mod world;
