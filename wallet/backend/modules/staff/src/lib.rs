// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Staff access: persons, security keys, sessions, rights and changes with signatures.
//!
//! Other modules see the trait and types of the interface and [`StaffError`]. The operations
//! stand in `docs/modules/staff.md` and `proto/wallet/v1/staff.proto`.

use kit_errors::codes::staff::Staff;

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
