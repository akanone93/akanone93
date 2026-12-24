// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests of the guard as a whole, with a bench that plays every other part of a cell.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::too_many_lines,
    missing_docs
)]

mod bench;
mod cell;
mod classes;
mod closed;
mod company;
mod database;
mod decision;
mod enrol;
mod exits;
#[path = "../../tests/findings.rs"]
mod findings;
mod lifts_releases;
mod limits;
pub(crate) mod pack;
mod people;
mod policy_register;
mod proven;
mod records;
mod registers;
mod staff;
mod staff_register;
mod standing;
mod stored;
mod two_proofs;
