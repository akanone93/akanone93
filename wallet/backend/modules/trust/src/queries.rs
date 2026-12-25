// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "trust", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a [u8]) -> ();
    write ReleaseKey = "queries/release_key.sql": (&'a str, &'a str, RowId) -> ();
    write EnsureProtection = "queries/ensure_protection.sql": (RowId) -> ();
    lock(10) LockProtection = "queries/lock_protection.sql": (&'a [RowId]) -> (RowId);
    read StopRow = "queries/stop_row.sql": (RowId) ->
        (String, i64, Option<String>, Option<String>, Option<String>, Option<RowId>, Option<RowId>,
         Option<At>, Option<At>, bool, Option<RowId>, Option<Vec<u8>>, i64, Option<At>,
         Option<RowId>);
    read LiftRow = "queries/lift_row.sql": (RowId, &'a str) ->
        (Option<String>, Option<RowId>, Option<RowId>, Option<RowId>, Option<String>,
         Option<String>, Option<RowId>, Option<String>, Option<RowId>, Option<RowId>, bool, bool,
         bool);
    write StartStop = "queries/start_stop.sql":
        (RowId, &'a str, &'a str, &'a str, Option<RowId>, Option<RowId>, Option<i64>) -> (i64, At);
    write InsertSteps = "queries/insert_steps.sql": (RowId, i64) -> ();
    write Keep = "queries/keep_stop.sql": (RowId) -> ();
    write BeginLift = "queries/begin_lift.sql":
        (RowId, i64, &'a str, i64, Option<RowId>, Option<RowId>, Option<RowId>, Option<&'a str>,
         Option<&'a str>, Option<RowId>, Option<&'a str>, Option<RowId>, Option<RowId>) -> (At);
    write SendLift = "queries/send_lift.sql": (RowId, i64, i64) -> ();
    write PostponeLift = "queries/postpone_lift.sql": (RowId, i64) -> ();
    write NoteLift = "queries/note_lift.sql": (RowId, i64, bool, bool) -> ();
    write EndLift = "queries/end_lift.sql": (RowId, i64) -> ();
    write Settle = "queries/settle.sql": (RowId) -> ();
    write Resend = "queries/resend.sql": (RowId) -> ();
    read DueLifts = "queries/due_lifts.sql": (i64) -> (RowId);
    write ClaimParty = "queries/claim_party.sql": (RowId) -> (RowId, i64, String, At, At, String, String, Option<RowId>);
    take ClaimDue = "queries/claim_due.sql": (i64) -> (RowId, i64, String, At, At, String, String, Option<RowId>);
    write StepDone = "queries/step_done.sql": (RowId, i64, &'a str, &'a str, At) -> ();
    write KeepOrder = "queries/keep_order.sql": (RowId, i64, RowId, &'a [u8]) -> ();
    read Steps = "queries/steps.sql": (RowId, i64) -> (String, String, Option<At>, i32);
    write MakeCode = "queries/make_code.sql": (RowId, &'a [u8]) -> (At);
    write EndCode = "queries/end_code.sql": (RowId) -> ();
    read CodeOf = "queries/code_of.sql": (RowId) -> (Option<Vec<u8>>);
    write UseCode = "queries/use_code.sql": (RowId) -> ();
    write LockNumber = "queries/lock_number.sql": (&'a str) -> (i64);
    write LockSource = "queries/lock_source.sql": (&'a str) -> (i64);
    read WrongTries = "queries/wrong_tries.sql": (&'a [u8]) -> (i64);
    write NoteTry = "queries/note_try.sql": (&'a [u8], bool) -> ();
    read SourceStops = "queries/source_stops.sql": (&'a [u8]) -> (i64);
    write NoteSource = "queries/note_source.sql": (&'a [u8]) -> ();
    write UseApproval = "queries/use_approval.sql": (RowId, &'a str) -> ();
    write PutOff = "queries/put_off.sql": (RowId, &'a str) -> (At);
    read PutOffNow = "queries/put_off_now.sql": (RowId) -> (String);
    read HasCode = "queries/has_code.sql": (RowId) -> (bool);
}
