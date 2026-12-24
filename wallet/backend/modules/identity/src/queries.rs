// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module. Locks are taken in the order access, device, session.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "identity", list = ALL;
    /// The access of a person, shared until the change is done.
    lock(1) LockAccess = "queries/lock_access.sql": (&'a [RowId]) -> (String);
    /// A phone, without a lock.
    read FindDevice = "queries/find_device.sql": (RowId) -> (RowId, String);
    /// A phone, shared until the change is done.
    lock(2) LockDevice = "queries/lock_device.sql": (&'a [RowId]) -> (RowId, String);
    /// A sign-in or session.
    read FindSession = "queries/find_session.sql":
        (RowId) -> (String, Option<RowId>, Option<RowId>, String, Option<Vec<u8>>, At, bool);
    /// A sign-in or session, locked for its change.
    lock(3) LockSession = "queries/lock_session.sql": (&'a [RowId]) -> (String, bool);
    /// Opens a sign-in.
    write AddSession = "queries/add_session.sql":
        (RowId, Option<RowId>, Option<RowId>, &'a str, Option<&'a [u8]>, i32) -> (At);
    /// Makes the running sign-in the session, once.
    write ActivateSession = "queries/activate_session.sql":
        (RowId, &'a str, &'a str, &'a [u8], i32) -> (At, At, At);
    /// The keys of a phone that count.
    read UsableKeys = "queries/usable_keys.sql": (RowId) -> (String, Vec<u8>, String);
    /// Whether a key of this phone has ended.
    read EndedKey = "queries/ended_key.sql": (&'a str, RowId) -> (String);
    /// Ends the approval key of a phone.
    write EndApprovalKey = "queries/end_approval_key.sql": (RowId) -> ();
    /// Adds a new approval key.
    write AddApprovalKey = "queries/add_approval_key.sql":
        (&'a str, &'a [u8], RowId, RowId, &'a [u8]) -> (String);
    /// Notes the answer of the guard.
    write SetGuardState = "queries/set_guard_state.sql": (&'a str, &'a str) -> ();
    /// A phone as a person sees it.
    read DeviceView = "queries/device_view.sql": (RowId) -> (
        RowId, Option<String>, Option<String>, Option<String>, String, Option<i16>, Vec<String>,
        Option<String>, At, Option<At>, Option<At>, bool
    );
    /// Counts an attempt in the present hour.
    write CountAttempt = "queries/count_attempt.sql": (&'a str, &'a [u8]) -> (i32);
    /// Voids the open code of a sign-in.
    write VoidCode = "queries/void_code.sql": (RowId, &'a str) -> ();
    /// Stores the hash of a new code.
    write AddCode = "queries/add_code.sql":
        (RowId, &'a str, &'a [u8], &'a [u8], i16, i32) -> (At);
    /// The open code of a sign-in, locked for one try.
    lock(4) LockCode = "queries/lock_code.sql": (&'a [RowId]) -> (RowId, String, Vec<u8>, bool);
    /// Counts one try of a code and ends it if it was right.
    write TryCode = "queries/try_code.sql": (RowId, bool) -> ();
    /// Stores a proof, once.
    write AddProof = "queries/add_proof.sql": (&'a [u8], RowId, &'a str) -> (String);
    /// The proofs that passed.
    read PassedProofs = "queries/passed_proofs.sql": (RowId) -> (String, At);
}
