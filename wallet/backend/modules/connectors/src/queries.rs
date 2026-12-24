// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "connector", list = ALL;
    write PutRegistration = "queries/put_registration.sql":
        (&'a str, &'a [String], &'a str, &'a [u8], &'a str, &'a str, &'a str, &'a [u8], &'a str) -> ();
    write DropOperations = "queries/drop_operations.sql": (&'a str) -> ();
    write PutOperations = "queries/put_operations.sql": (&'a str, &'a str) -> ();
    write AddHealth = "queries/add_health.sql": (&'a str, At) -> ();
    write SetUse = "queries/set_use.sql": (&'a str, &'a str) -> ();
    write LockHealth = "queries/lock_health.sql": (&'a str) -> (String, Option<String>, i32, i32, RowId);
    write SetHealth = "queries/set_health.sql":
        (&'a str, &'a str, Option<&'a str>, i32, i32, &'a str, At, bool) -> ();
    read FindRegistration = "queries/find_registration.sql":
        (&'a str) -> (String, String, String, Vec<u8>, Vec<u8>, Vec<String>, Vec<String>);
    read FindStatus = "queries/find_status.sql": (&'a str) -> (Option<String>);
    read ListRoutesQuery = "queries/list_routes.sql": (&'a str) -> (String);
    write LockCall = "queries/lock_call.sql": (RowId) -> (String);
    read CallJson = "queries/call_json.sql": (RowId, bool) -> (Option<String>);
    read FindFacts = "queries/facts.sql": (&'a str, &'a str) -> (String);
    write NextNumber = "queries/next_number.sql": (&'a str) -> (i64);
    read FindByKey = "queries/find_by_key.sql":
        (&'a str, RowId) -> (RowId, String, String, String, String);
    write InsertCall = "queries/insert_call.sql": (&'a str) -> ();
    read Used = "queries/used.sql": (RowId, &'a str, &'a str) -> (RowId);
    write Bind = "queries/bind.sql": (RowId, &'a str) -> ();
    write Settle = "queries/settle.sql": (RowId, &'a str) -> ();
    write AddAttempt = "queries/add_attempt.sql": (&'a str) -> ();
    write AnswerAttempt = "queries/answer_attempt.sql":
        (RowId, &'a str, i32, i64, &'a str, Option<&'a str>, bool) -> ();
    read Stale = "queries/stale.sql": (At, i64) -> (RowId, i32);
    write OpenItem = "queries/open_item.sql": (RowId, &'a str, &'a str, RowId) -> ();
    read Over = "queries/over.sql": (At, i64) -> (RowId);
    write Handed = "queries/handed.sql": (RowId, bool, At, At, bool) -> ();
    read Enquirable = "queries/enquirable.sql": (At, i64) -> (RowId);
    write Aged = "queries/aged.sql": (At, i64) -> (RowId, String, String, i64);
    read ScopeStopped = "queries/scope_stopped.sql": (&'a str) -> (i64);
    write AddStop = "queries/add_stop.sql": (i64, &'a str, Option<At>) -> ();
    read MainBlocked = "queries/main_blocked.sql": (&'a str) -> (String);
    write Tally = "queries/tally.sql": (&'a str, &'a str, &'a str) -> (bool);
    read DueProbes = "queries/due_probes.sql": (&'a str, At) -> (String, i64, i32);
    write SetBreaker = "queries/set_breaker.sql":
        (&'a str, &'a str, &'a str, i64, i32, Option<At>, At) -> ();
    write PauseAll = "queries/pause_all.sql": (At) -> ();
    write SkipNumbers = "queries/skip_numbers.sql": () -> ();
    read Slow = "queries/slow.sql": (&'a str) -> (bool);
    read Hours = "queries/hours.sql": (&'a str) -> (Option<String>);
    read Told = "queries/told.sql": (&'a str) -> (String);
    read NotHanded = "queries/not_handed.sql": (At, i64) -> (RowId);
    write RepeatCall = "queries/repeat_call.sql": (RowId, At) -> ();
    read Due = "queries/due.sql": (At, i64) -> (RowId);
}
