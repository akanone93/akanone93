// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the PIN service against a real database. Each test has a database of its
//! own, a clock that only the test moves, and looks for every PIN in a dump at its end.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::too_many_lines,
    unreachable_pub,
    clippy::disallowed_types,
    clippy::zombie_processes,
    clippy::manual_assert_eq,
    clippy::explicit_auto_deref,
    clippy::inconsistent_struct_constructor,
    clippy::unused_self,
    clippy::format_collect,
    dead_code
)]

#[path = "../support/keys.rs"]
mod keys;
#[path = "../support/seal.rs"]
mod seal;

mod check;
mod db;
mod lists;
mod parts;
mod rights;
mod set;
mod staff;
mod world;
