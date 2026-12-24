// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Interfaces that many modules implement, or that a module calls although it may not call who
//! implements them. Each stands here once, with its types, its fake and its suite, so that the
//! caller has one form for all.
//!
//! They have no errors of their own: an implementation passes those of its module on with
//! [`Refusal::pass`](crate::Refusal::pass). A row of a module document whose purpose is only the
//! name of one of them says that the module implements it; its operations then do not stand in
//! the `.proto` file of the module.

pub mod closure;
pub mod queue;
pub mod wallet_use;

use crate::{Access, Assurance, Effect, Operation};

/// The names of the interfaces, as the documents write them.
pub const NAMES: &[&str] = &["ClosureParticipant", "StaffQueue", "WalletUse"];

/// An operation between modules: no person, no approval, no feature.
const fn operation(
    name: &'static str,
    full_name: &'static str,
    access: &'static [Access],
) -> Operation {
    Operation {
        name,
        full_name,
        effect: Effect::Reads,
        access,
        permissions: &[],
        feature: "",
        assurance: Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: true,
    }
}
