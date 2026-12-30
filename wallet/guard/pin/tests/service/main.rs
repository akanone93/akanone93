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
    dead_code,
    reason = "a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; the values are small and fixed; the test reads its surroundings and starts programs; one case is told in one place; helpers shared between test files; the test starts programs and keeps its own state; the programs end with the test; the assertion says what was expected; the types are written out; fields are listed in the order of the documents; helpers keep the form of the fixture; short test texts are built; each test program uses a part of the shared helpers"
)]

#[path = "../support/keys.rs"]
mod keys;
#[path = "../support/seal.rs"]
mod seal;

mod check;
mod db;
mod lists;
mod parts;
#[path = "../../../door/tests/support/pki.rs"]
mod pki;
mod program;
mod rights;
mod set;
mod staff;
mod world;
