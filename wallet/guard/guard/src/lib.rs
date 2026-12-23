// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guard: the program that must agree before money leaves (`modules/guard.md`).

mod canonical;
mod decision;
mod home;
mod people;
mod policy;
mod refusal;
mod request;
mod staff;
mod table;
#[cfg(test)]
mod tests;
mod time;

pub use decision::facts::{Approver, CompanyStep, TechnicalUser};
pub use home::{Home, Origins, Part};
pub use people::KeyKind;
pub use policy::{Cap, CapKind, CapOf, CapValue, Policy, PolicyContent};
pub use refusal::GuardError;
pub use request::{
    Confirmation, ConfirmationMethod, EndedAttempt, Evidence, Item, PermitAnswer, PermitRequest,
    StaffSignature,
};
pub use staff::entries::{EntryKind, StaffEntry};
pub use table::Mode;
