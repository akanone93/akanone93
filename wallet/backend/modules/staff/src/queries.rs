// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module, each in a file of its own. Locks: persons first.
//! The rules of rights and changes stand in the functions of the database.

use kit_db::{At, RowId};

/// A person as it is stored.
pub(crate) type PersonRow = (
    RowId,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    String,
    Option<String>,
    Option<RowId>,
    String,
    i64,
    Option<At>,
);

/// A session with the place of its person and whether it is open.
pub(crate) type SessionRow = (
    RowId,
    RowId,
    RowId,
    String,
    String,
    At,
    At,
    At,
    bool,
    Vec<u8>,
);

/// A key of one person.
pub(crate) type KeyRow = (
    RowId,
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    String,
    Option<At>,
    Vec<u8>,
);

/// A change with the roles that can sign it and whether one of them is signed in. The texts
/// are kind, operation, reference, effect and state.
pub(crate) type ChangeRow = (
    RowId,
    Vec<String>,
    Vec<u8>,
    i16,
    Option<i64>,
    Option<String>,
    Option<String>,
    RowId,
    At,
    Vec<u8>,
    At,
    Option<At>,
    Option<RowId>,
    Vec<String>,
    bool,
);

/// An emergency access with those who approved it.
pub(crate) type EmergencyRow = (
    RowId,
    RowId,
    RowId,
    String,
    Vec<u8>,
    Vec<RowId>,
    Option<At>,
    Option<At>,
    Option<String>,
    Option<RowId>,
    i64,
);

/// A confirmation of a right that was asked for.
pub(crate) type ReviewRow = (
    RowId,
    RowId,
    RowId,
    String,
    String,
    At,
    Option<RowId>,
    Option<String>,
    Option<At>,
);

kit_db::queries! {
    module = "staff", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a [u8], &'a [u8]) -> (String);
    read LatestSetting = "queries/latest_setting.sql": () -> (i64, String);
    write AddSetting = "queries/add_setting.sql": (i64, &'a str) -> ();
    lock(1) LockPeople = "queries/lock_people.sql": (&'a [RowId]) -> (RowId, String, i64, bool);
    read MayRelease = "queries/may_release.sql": (&'a [RowId]) -> (bool);
    read KeyByCredential = "queries/key_by_credential.sql":
        (&'a [u8]) -> (RowId, RowId, Vec<u8>, String, Vec<u8>);
    read KeyById = "queries/key_by_id.sql":
        (RowId) -> (RowId, Vec<u8>, String, Vec<u8>, String, String, Option<At>);
    read KeysOfPerson = "queries/keys_of_person.sql": (RowId) -> (RowId, Vec<u8>, Vec<u8>, String, String, String, Option<At>, Vec<u8>);
    write AddCeremony = "queries/add_ceremony.sql": (RowId, &'a [u8], &'a [u8]) -> (At);
    write UseCeremony = "queries/use_ceremony.sql": (RowId) -> (Vec<u8>, Vec<u8>);
    read CountRefusals = "queries/count_refusals.sql": (RowId) -> (i64);
    write AddRefusal = "queries/add_refusal.sql": (RowId, Option<RowId>, &'a str) -> ();
    write EndDead = "queries/end_dead.sql": (RowId, i32, i32) -> (RowId);
    read LiveSessions = "queries/live_sessions.sql": (RowId) -> (RowId);
    write AddSession = "queries/add_session.sql":
        (RowId, RowId, RowId, &'a [u8], &'a str, i32) -> (RowId);
    write NoteSignIn = "queries/note_sign_in.sql": (RowId) -> ();
    /// Takes the counter of a key; false if it did not rise.
    write CountKey = "queries/count_key.sql": (RowId, i64) -> (bool);
    write UseKey = "queries/use_key.sql": (RowId) -> (i64);
    read Session = "queries/session.sql": (RowId) ->
        (RowId, RowId, RowId, String, String, At, At, At, bool, Vec<u8>);
    write TouchSession = "queries/touch_session.sql": (RowId) -> ();
    write EndSessions = "queries/end_sessions.sql": (&'a [RowId]) -> (RowId);
    read ListOwnSessions = "queries/list_sessions.sql": (RowId, RowId, i64, i32, i32) ->
        (RowId, RowId, RowId, String, String, At, At, At, bool, Vec<u8>);
    read SessionsOfKey = "queries/sessions_of_key.sql": (RowId) -> (RowId);
    read StoppedSessions = "queries/stopped_sessions.sql": (&'a [Vec<u8>]) -> (RowId, RowId);
    write AddPerson = "queries/add_person.sql":
        (RowId, &'a [u8], &'a [u8], &'a [u8], &'a str, &'a str, &'a str, Option<&'a str>,
         Option<RowId>, RowId, RowId) -> (RowId);
    read Person = "queries/person.sql": (RowId) ->
        (RowId, Vec<u8>, Vec<u8>, Vec<u8>, String, String, String, Option<String>, Option<RowId>,
         String, i64, Option<At>);
    read ListPersons = "queries/list_people.sql":
        (Option<&'a str>, Option<&'a str>, RowId, i64) ->
        (RowId, Vec<u8>, Vec<u8>, Vec<u8>, String, String, String, Option<String>, Option<RowId>,
         String, i64, Option<At>);
    read PersonByRef = "queries/person_by_ref.sql": (&'a str) -> (RowId);
    write SetState = "queries/set_state.sql": (RowId, &'a str) -> ();
    write Enrol = "queries/enrol.sql":
        (RowId, RowId, RowId, RowId, &'a [u8], &'a [u8], &'a [u8], &'a str, &'a str) -> (String);
    write AddFurtherKey = "queries/add_key.sql":
        (RowId, RowId, RowId, &'a [u8], &'a [u8], &'a [u8], &'a str, &'a str) -> (String);
    write EndOneKey = "queries/end_key.sql": (RowId) -> (String);
    write AddProposal = "queries/add_proposal.sql": (RowId, &'a str, &'a str) -> ();

    /// The rights of the person of a live session that count now, for display.
    read RightsNow = "queries/rights_now.sql": (RowId) -> (String);
    write Act = "queries/act.sql": (RowId, &'a [&'a str]) -> (bool);
    read HoldsHere = "queries/holds_here.sql": (RowId, &'a [&'a str]) -> (bool, String);
    read Role = "queries/role.sql": (&'a str) -> (Vec<String>, i64);
    read KnownRights = "queries/known_rights.sql": (&'a [&'a str]) -> (i64);
    read RoleFit = "queries/role_fit.sql":
        (RowId, &'a str, &'a str, i32, &'a str) -> (bool, bool, bool);
    read RoleText = "queries/role_text.sql": (&'a str, &'a [&'a str]) -> (String);
    read EndedKeys = "queries/ended_keys.sql": () -> (RowId, Vec<u8>, Vec<u8>);
    read AssignmentText = "queries/assignment_text.sql":
        (RowId, &'a str, &'a [&'a str], &'a [&'a str], Option<i64>, Option<&'a str>, &'a str,
         &'a str) -> (String);
    write PutRoleNow = "queries/put_role.sql": (&'a str, &'a [&'a str], &'a str) -> (String);
    write Assign = "queries/assign.sql":
        (RowId, &'a str, &'a [&'a str], &'a [&'a str], Option<i64>, Option<&'a str>, &'a str,
         &'a str, &'a str) -> (String);
    read Assignment = "queries/assignment.sql": (RowId) ->
        (RowId, RowId, String, Vec<String>, Vec<String>, Option<i64>, Option<String>, String,
         String, bool);
    read AssignmentsOf = "queries/assignments_of.sql": (RowId) ->
        (RowId, RowId, String, Vec<String>, Vec<String>, Option<i64>, Option<String>, String,
         String, bool);
    write EndOneAssignment = "queries/end_assignment.sql": (RowId, RowId) -> (String);
    read ListRolesPage = "queries/list_roles.sql": (&'a str, i64) ->
        (String, Vec<String>, i64, Vec<RowId>, Vec<String>);
    read UnusedRights = "queries/unused_rights.sql": (&'a [&'a str]) -> (String, RowId, String, At);
    read ListVersion = "queries/list_version.sql": () -> (i64);
    read ListEntries = "queries/list_entries.sql": (i64) ->
        (RowId, RowId, String, Vec<String>, Vec<String>, Option<i64>, Option<String>, String,
         String, bool, Vec<String>, Vec<u8>, String);
    read SignaturesOf = "queries/signatures_of.sql": (&'a [RowId]) ->
        (RowId, RowId, Vec<u8>, String, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, At);
    read OpenChange = "queries/open_change.sql": (&'a str, &'a str) -> (RowId, At, At, bool);
    write Prepare = "queries/prepare.sql":
        (RowId, &'a [&'a str], &'a [u8], &'a [u8], &'a str, i16, Option<i64>, Option<&'a str>,
         Option<&'a str>, RowId, At, At, &'a [u8], Option<RowId>, &'a [RowId]) -> (String, Option<RowId>);
    read SignData = "queries/sign_data.sql": (RowId) -> (Vec<u8>, i16);
    read Change = "queries/change.sql": (RowId, Option<RowId>) ->
        (RowId, Vec<String>, Vec<u8>, i16, Option<i64>, Option<String>, Option<String>, RowId, At, Vec<u8>, At, Option<At>, Option<RowId>, Vec<String>, bool);
    read ListChangesPage = "queries/list_changes.sql":
        (RowId, Option<&'a str>, Option<&'a str>, Option<RowId>, i64) ->
        (RowId, Vec<String>, Vec<u8>, i16, Option<i64>, Option<String>, Option<String>, RowId, At, Vec<u8>, At, Option<At>, Option<RowId>, Vec<String>, bool);
    write Sign = "queries/sign.sql":
        (RowId, RowId, RowId, &'a [u8], &'a str, &'a [u8], &'a [u8], &'a [u8], &'a [u8], i64)
        -> (String, Option<String>);
    write Object = "queries/object_change.sql": (RowId, RowId) -> (String);
    write Withdraw = "queries/withdraw.sql": (RowId, RowId) -> (String);
    read EmergencyText = "queries/emergency_text.sql":
        (RowId, RowId, &'a str, &'a [u8], i32) -> (String);
    write MayRequest = "queries/may_request.sql": (RowId, &'a str) -> (String);
    write AddEmergency = "queries/add_emergency.sql":
        (RowId, RowId, RowId, RowId, &'a str, &'a [u8], &'a [u8], i32) -> (String);
    write StartEmergency = "queries/start_emergency.sql": (RowId) -> (String);
    write CheckOne = "queries/check_emergency.sql": (RowId, RowId, RowId, &'a str) -> (String);
    read Emergency = "queries/emergency.sql": (RowId) ->
        (RowId, RowId, RowId, String, Vec<u8>, Vec<RowId>, Option<At>, Option<At>, Option<String>, Option<RowId>, i64);
    read EmergencySteps = "queries/emergency_steps.sql":
        (&'a [RowId]) -> (RowId, String, String, At);
    read ListEmergenciesPage = "queries/list_emergencies.sql": (RowId, RowId, i64) ->
        (RowId, RowId, RowId, String, Vec<u8>, Vec<RowId>, Option<At>, Option<At>, Option<String>, Option<RowId>, i64);
    read Review = "queries/review.sql": (RowId) ->
        (RowId, RowId, RowId, String, String, At, Option<RowId>, Option<String>, Option<At>);
    read ListReviewsPage = "queries/list_reviews.sql": (&'a str, RowId, i64) ->
        (RowId, RowId, RowId, String, String, At, Option<RowId>, Option<String>, Option<At>);
    write Decide = "queries/decide_review.sql": (RowId, RowId, &'a str) -> (String);
    write OidcIssue = "queries/oidc_issue.sql":
        (RowId, RowId, &'a str, &'a [u8], &'a str, &'a str) -> (Option<String>);
    write OidcRedeem = "queries/oidc_redeem.sql":
        (&'a str, RowId, &'a str, &'a str) -> (RowId, String);
    read ClientText = "queries/client_text.sql":
        (RowId, &'a str, &'a [&'a str], &'a [&'a str], &'a [u8]) -> (String);
    write PutClientNow = "queries/put_client.sql":
        (RowId, &'a str, &'a [&'a str], &'a [&'a str], &'a [u8], &'a str) -> (String);
    read Client = "queries/client.sql": (RowId) ->
        (RowId, String, Vec<String>, Vec<String>, Vec<u8>, i64);
    read ListClientsPage = "queries/list_clients.sql": (RowId, i64) ->
        (RowId, String, Vec<String>, Vec<String>, Vec<u8>, i64);
    write EndUnused = "queries/end_unused.sql": (i32) -> (i64);
    write NoticeUnused = "queries/notice_unused.sql": (i32) -> (RowId, String, At);
    write TakeCeremonyList = "queries/take_ceremony_list.sql":
        (i64, Option<&'a [u8]>, &'a [u8], &'a str, &'a str, &'a [RowId], &'a [&'a str]) -> (String);
    write CeremonyPerson = "queries/ceremony_person.sql":
        (RowId, &'a str, &'a [u8], &'a [u8], &'a [u8]) -> (String);
    write CeremonyKey = "queries/ceremony_key.sql":
        (RowId, RowId, &'a [u8], &'a [u8], &'a [u8], &'a str, &'a str, &'a str) -> (String);
    write CeremonyActivate = "queries/ceremony_activate.sql": (RowId) -> (String);
    write AddRelative = "queries/add_relative.sql": (RowId, RowId) -> ();
    read Relative = "queries/relative.sql": (RowId, RowId) -> (bool);
    write ConfirmOne = "queries/confirm_relative.sql": (RowId, RowId, RowId) -> ();
    write AskReviews = "queries/ask_reviews.sql": () -> (String, i64);
    write LapseReviews = "queries/lapse_reviews.sql": () -> (i64);
    write SuspendIdle = "queries/suspend_idle.sql": () -> (RowId);
    write ExpireChanges = "queries/expire_changes.sql": () -> (RowId, String, i16, Vec<u8>, RowId);
    write EndEmergencies = "queries/end_emergencies.sql": () -> (RowId, RowId, String);
    write AddTokenKey = "queries/add_token_key.sql": (&'a str, &'a [u8]) -> ();
    read SameTokenKey = "queries/same_token_key.sql": (&'a str, &'a [u8]) -> (bool);
    write EndTokenKey = "queries/end_token_key.sql": (&'a str, bool) -> ();
    read TokenKeys = "queries/token_keys.sql": () -> (String, Vec<u8>, bool);
    read ReadyKeys = "queries/ready_keys.sql": (i32) -> (i64);
    write KeysListed = "queries/keys_listed.sql": (&'a str) -> ();
    read SigningKey = "queries/signing_key.sql": (i32, RowId) -> (String);
    write RaiseListTime = "queries/raise_list_time.sql": () -> ();
    write LockListState = "queries/lock_list_state.sql": () -> (bool, At, i64);
    read ListEnds = "queries/list_ends.sql": () -> (RowId);
    /// The number of the list that is made.
    write ListTold = "queries/list_told.sql": (i64) -> ();
    /// Keeps one signed list under the number of the state.
    write AddSignedList = "queries/add_signed_list.sql": (i64, &'a [u8]) -> ();
    /// The kept lists from a number on.
    read SignedLists = "queries/signed_lists_from.sql": (i64) -> (Vec<u8>);
    /// Removes the lists that no part needs any more.
    write DropOldLists = "queries/drop_old_lists.sql": () -> ();
}
