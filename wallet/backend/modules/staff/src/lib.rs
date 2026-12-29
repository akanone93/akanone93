// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Staff access: persons, security keys, sessions, rights and changes with signatures.
//!
//! Other modules see the trait and types of the interface and [`StaffError`]. The operations
//! stand in `docs/modules/staff.md` and `proto/wallet/v1/staff.proto`.

mod ceremony;
mod changes;
mod common;
mod delivered;
mod drafts;
mod emergency;
mod end_lists;
mod fault;
mod interface;
mod keys;
mod lists;
mod module;
mod once;
mod outside;
mod persons;
mod ports;
mod provider;
mod queries;
mod relatives;
mod rights;
mod secrets;
mod settings;
mod signin;
mod token;
mod tools;
mod upkeep;
mod views;
mod webauthn;

pub use ceremony::Ceremony;
pub use delivered::delivered_roles;
pub use end_lists::{ListRefusal, Sign, add_token_key, end_token_key, lists_from, publish_list};
pub use interface::*;
pub use lists::rights_answer;
pub use module::StaffModule;
pub use ports::{Attested, DirectoryReport, Loaded, Outside, SettingsVersion, TokenClaims, Trust};
pub use provider::{Authorize, IdClaims, ProviderKeys, Redeem, authorize, redeem};
pub use secrets::Secrets;

use kit_db::Migration;
use kit_errors::codes::staff::Staff;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "staff"
);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        110,
        "0110_staff",
        include_str!("../../../migrations/0110_staff.sql"),
    ),
    Migration::new(
        111,
        "0111_staff_rights",
        include_str!("../../../migrations/0111_staff_rights.sql"),
    ),
    Migration::new(
        112,
        "0112_staff_right_list",
        include_str!("../../../migrations/0112_staff_right_list.sql"),
    ),
    Migration::new(
        113,
        "0113_staff_changes",
        include_str!("../../../migrations/0113_staff_changes.sql"),
    ),
    Migration::new(
        114,
        "0114_staff_emergency",
        include_str!("../../../migrations/0114_staff_emergency.sql"),
    ),
    Migration::new(
        381,
        "0381_staff_relatives_ceremony",
        include_str!("../../../migrations/0381_staff_relatives_ceremony.sql"),
    ),
    Migration::new(
        386,
        "0386_staff_signed_lists",
        include_str!("../../../migrations/0386_staff_signed_lists.sql"),
    ),
    Migration::new(
        389,
        "0389_staff_signed_list",
        include_str!("../../../migrations/0389_staff_signed_list.sql"),
    ),
    Migration::new(
        424,
        "0424_staff_provider",
        include_str!("../../../migrations/0424_staff_provider.sql"),
    ),
    Migration::new(
        426,
        "0426_staff_key_counter",
        include_str!("../../../migrations/0426_staff_key_counter.sql"),
    ),
    Migration::new(
        432,
        "0432_staff_first_administrators",
        include_str!("../../../migrations/0432_staff_first_administrators.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why staff access refuses. A refused request changes nothing that it asked for.
    pub enum StaffError(Staff) {
        /// No valid session, or no signature of the browser key.
        StaffNotSignedIn = STAFF_NOT_SIGNED_IN, Unauthenticated, No;
        /// Unknown or ended key, model not permitted, or no check of the person.
        KeyNotAccepted = KEY_NOT_ACCEPTED, Unauthenticated, No;
        /// The right, its scope or its time does not cover the request.
        StaffRightMissing = STAFF_RIGHT_MISSING, PermissionDenied, No;
        /// Two rights that may not meet.
        RightsInConflict = RIGHTS_IN_CONFLICT, FailedPrecondition, No;
        /// The operation needs a change with signatures.
        SignatureNeeded = SIGNATURE_NEEDED, FailedPrecondition, NewIntention;
        /// The signer prepared the change or has signed already.
        SamePerson = SAME_PERSON, PermissionDenied, No;
        /// The content no longer has the signed digest.
        ChangeDiffers = CHANGE_DIFFERS, FailedPrecondition, No;
        /// Expired, withdrawn, objected or already applied.
        ChangeOver = CHANGE_OVER, FailedPrecondition, No;
        /// The waiting time has not passed.
        ChangeWaiting = CHANGE_WAITING, FailedPrecondition, NewIntention;
        /// No signature from the safety console.
        SecondLookMissing = SECOND_LOOK_MISSING, FailedPrecondition, NewIntention;
        /// The person is invited, suspended or has left.
        PersonNotActive = PERSON_NOT_ACTIVE, FailedPrecondition, No;
        /// Fewer than two keys would be left.
        TwoKeysNeeded = TWO_KEYS_NEEDED, FailedPrecondition, No;
        /// A person of one group for a task of another.
        GroupsSeparated = GROUPS_SEPARATED, PermissionDenied, No;
        /// The record belongs to the person or a relative.
        OwnRecord = OWN_RECORD, PermissionDenied, No;
        /// The signed lists could not be renewed; only reading and stopping remain.
        ListsTooOld = LISTS_TOO_OLD, FailedPrecondition, NewIntention;
        /// Unknown procedure, or an earlier access was not checked.
        EmergencyNotPossible = EMERGENCY_NOT_POSSIBLE, FailedPrecondition, No;
        /// A managed computer is required.
        ComputerNotKnown = COMPUTER_NOT_KNOWN, PermissionDenied, No;
    }
}

/// The checks that every implementation of [`StaffApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, StaffError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, StaffError>(bench, OPERATIONS, CASES, &[]).await
    }
}
