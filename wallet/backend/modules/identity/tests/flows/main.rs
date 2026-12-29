// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in against a real database: codes by message and the session of a trusted phone.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unused_async_trait_impl,
    clippy::disallowed_methods,
    reason = "a test may stop at a broken answer; its keys and doubles are its own"
)]

mod approvals;
mod bank;
mod blocking;
mod browser;
mod code_owner;
mod codes;
mod events;
mod external;
mod factors;
mod first_pin;
mod guardian;
mod handed;
mod held;
mod interface;
mod kill;
mod kill_more;
mod limits;
mod lists;
mod measure;
mod newphone;
mod once;
mod passkeys;
mod payer;
mod phone;
mod pin;
mod platform;
mod protection;
mod reading;
mod recovery;
mod recovery_done;
mod recovery_person;
mod recovery_pin;
mod recovery_review;
mod recovery_set;
mod recovery_wait;
mod removal;
mod risk;
mod roles;
mod sealed;
mod sessions;
mod signals;
mod stage;
mod stage_approvals;
mod stage_means;
mod stage_persons;
mod stage_signin;
mod stops;
mod ussd;
mod web;
mod world;
