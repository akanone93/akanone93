// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine on a real database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may stop"
)]

mod accounted;
mod arriving;
mod asked;
mod bills;
mod cancel;
mod canonical;
mod checks;
mod claim_faults;
mod claims;
mod companies;
mod company_attacks;
mod containers;
mod counter;
mod crash;
mod debits;
mod designed;
mod ended;
mod exchange;
mod fixtures;
mod flows;
mod goals;
mod governance;
mod helping;
mod joint;
mod kill;
mod mandates;
mod model;
mod open_outcomes;
mod outside;
mod owed;
mod owed_attacks;
mod parked;
mod parked_ends;
mod parked_facts;
mod pins;
mod programs;
mod proofs;
mod proofs_owned;
mod proofs_told;
mod random;
mod random_waits;
mod reads;
mod receiving;
mod refusals;
mod remit;
mod replay;
mod reversal;
mod sea;
mod second;
mod sending;
mod sending_faults;
mod sending_window;
mod services;
mod shops;
mod staff_queue;
mod standing;
mod states;
mod store;
mod timing;
mod world;
