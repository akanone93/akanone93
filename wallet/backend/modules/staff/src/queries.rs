// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module, each in a file of its own. Locks: persons first.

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

kit_db::queries! {
    module = "staff", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a [u8], &'a [u8]) -> (String);
    read LatestSetting = "queries/latest_setting.sql": () -> (i64, String);
    write AddSetting = "queries/add_setting.sql": (i64, &'a str) -> ();
    lock(1) LockPeople = "queries/lock_people.sql": (&'a [RowId]) -> (RowId, String, i64, bool);
    read ActiveAmong = "queries/active_among.sql": (&'a [RowId]) -> (RowId);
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
}
