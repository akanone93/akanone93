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
mod service;
mod staff;
mod store;
mod table;
#[cfg(test)]
mod tests;
mod time;

pub use decision::Use;
pub use decision::caps::{Bucket, Limit, Reached, Window};
pub use decision::decide::{Decision, Facts, Permit, decide};
pub use decision::facts::{
    Approver, CompanyRule, CompanyStep, DebitWill, Mandate, Registered, Registers, TechnicalUser,
};
pub use decision::payee::{Labelled, Labels};
pub use decision::settle::{Attempt, Books, Cover, Grant, Heard, Refused, UsedBefore};
pub use decision::stops::{Held, Stops};
pub use home::{Home, Origins, Part, UsedStatement};
pub use people::{KeyKind, KnownKeys, RegisteredKey};
pub use policy::bounds::{hold, loosens};
pub use policy::{Cap, CapKind, CapOf, CapValue, Policy, PolicyContent};
pub use refusal::{GuardError, RowName};
pub use request::{
    Confirmation, ConfirmationMethod, EndedAttempt, Evidence, Item, PermitAnswer, PermitRequest,
    StaffSignature,
};
pub use service::{
    Clock, DestinationGrant, Enrolment, Guard, MandateGrant, Operation, Record, ReleaseChange,
    Signed, Signer, lift_content, policy_reference,
};
pub use staff::entries::{EntryKind, StaffEntry, Taking, take_ceremony};
pub use staff::{Assigned, Credential, Right, StaffList, When};
pub use store::alarms::{Alarm, Notice};
pub use table::Mode;

/// Name and text of each migration file.
macro_rules! migrations {
    ($($name:literal),+) => {
        &[$(($name, include_str!(concat!("../migrations/", $name, ".sql")))),+]
    };
}

/// The schema of the guard, in its order.
pub const MIGRATIONS: &[(&str, &str)] = migrations!(
    "0001_guard",
    "0002_keys_and_staff",
    "0003_policy",
    "0004_lifts_and_releases",
    "0005_doors",
    "0006_proven",
    "0007_records",
    "0008_sealed"
);
