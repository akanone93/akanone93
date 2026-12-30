// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, Digest, RowId};

/// The row of a privacy request.
pub(crate) type RequestRow = (
    String,
    String,
    String,
    String,
    i64,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    bool,
    At,
);

kit_db::queries! {
    module = "consent", list = ALL;
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, Digest) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, Digest, &'a [u8]) -> (String);
    write Give = "queries/give.sql": (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, Option<&'a [u8]>, Option<Digest>, Option<&'a str>, &'a str, Option<&'a str>, &'a str, &'a [String], Option<i64>) -> (String, Option<String>, Option<String>);
    write Withdraw = "queries/withdraw.sql": (&'a str, Option<&'a [String]>, &'a str) -> (String, Option<String>);
    write EndReceiver = "queries/end_receiver.sql": (&'a str) -> (String);
    write ExpireDue = "queries/expire_due.sql": (i32) -> (String);
    read Allowed = "queries/check.sql": (&'a str, &'a str, &'a str, &'a [String]) -> (String);
    read Record = "queries/record.sql": (&'a str) -> (String, String);
    read ListRecords = "queries/list_records.sql": (&'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64) -> (String);
    read PendingTerms = "queries/pending_terms.sql": (&'a str) -> (String);
    read Partners = "queries/partners.sql": (&'a str, Option<&'a str>, i64) -> (String, String);
    write PublishTerms = "queries/publish_terms.sql": (&'a str, &'a str, &'a str, &'a str, At, Option<At>) -> ();
    read LiveRecord = "queries/live_record.sql": (&'a str) -> (bool);
    write MarkUsed = "queries/mark_used.sql": (&'a str, At) -> ();
    write NoteAttempt = "queries/note_attempt.sql": (&'a str, At) -> ();
    write StartRequest = "queries/start_request.sql": (RowId, &'a str, &'a str, &'a str, Option<&'a [u8]>, &'a [String], bool, i64) -> (String, String);
    read Request = "queries/request.sql": (&'a str) -> (String, String, String, String, i64, Option<Vec<u8>>, Option<Vec<u8>>, bool, At);
    lock(10) LockRequest = "queries/lock_request.sql": (&'a [RowId]) -> (RowId);
    read ListRequests = "queries/list_requests.sql": (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64) -> (String, String, String, String, i64, Option<Vec<u8>>, Option<Vec<u8>>, bool, At);
    write MoveRequest = "queries/move_request.sql": (&'a str, &'a str, Option<&'a str>, Option<&'a [u8]>) -> ();
    write FinishRequest = "queries/finish_request.sql": (&'a str, Option<&'a str>, i64) -> ();
    write Restrict = "queries/restrict.sql": (&'a str) -> ();
    write AddParts = "queries/add_parts.sql": (&'a str, &'a [String]) -> ();
    write PutPart = "queries/put_part.sql": (&'a str, &'a str, &'a str, Option<&'a [u8]>, Option<Digest>) -> ();
    read Part = "queries/part.sql": (&'a str, &'a str) -> (String, Option<Digest>);
    read Parts = "queries/parts.sql": (&'a str) -> (String, String, Option<Vec<u8>>);
    write FailParts = "queries/fail_parts.sql": (&'a str) -> ();
    read Unconfirmed = "queries/unconfirmed.sql": (i64, i64) -> (String);
    read ExpiredFiles = "queries/expired_files.sql": (i64) -> (String, Option<String>);
    write FileDeleted = "queries/file_deleted.sql": (&'a str) -> ();
    write PlaceHoldRow = "queries/place_hold.sql": (RowId, &'a str, &'a [String], bool, &'a [u8], &'a str, &'a str) -> ();
    read Hold = "queries/hold.sql": (&'a str) -> (String, Vec<u8>, String);
    lock(20) LockHold = "queries/lock_hold.sql": (&'a [RowId]) -> (RowId);
    write LiftHoldRow = "queries/lift_hold.sql": (&'a str, &'a str, &'a str, &'a [u8]) -> ();
    read ListHoldRows = "queries/list_holds.sql": (Option<&'a str>, Option<&'a str>, Option<&'a str>, i64) -> (String, Vec<u8>, String);
    read Past = "queries/past.sql": (&'a str) -> (bool);
    write SetRule = "queries/set_rule.sql": (&'a str, Option<i32>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i32) -> ();
    read Rules = "queries/rules.sql": () -> (String, String, String);
    write OpenRun = "queries/open_run.sql": (RowId, i64) -> (String, String);
    /// Waits for a hold that is being placed and keeps a new one waiting (`CNS-063`).
    read HoldGate = "queries/hold_gate.sql": () -> (bool,);
    /// Marks the items that a hold covers by now.
    write HoldItems = "queries/hold_items.sql": (&'a str, &'a str, &'a str, &'a [String]) -> (String,);
    write Claim = "queries/claim.sql": (&'a str, &'a str, &'a str, &'a str, i64, i32) -> (String);
    write Settle = "queries/settle.sql": (&'a str, &'a str, &'a str, &'a [String], &'a str) -> ();
    write CloseRun = "queries/close_run.sql": (&'a str, bool) -> (String);
    read ListRuns = "queries/list_runs.sql": (Option<&'a str>, Option<&'a str>, i64) -> (String);
    write AddDeletion = "queries/add_deletion.sql": (&'a str, &'a str) -> ();
    read OpenDeletion = "queries/open_deletion.sql": (&'a str) -> (String);
    read AccountClosed = "queries/account_closed.sql": (&'a str) -> (bool);
    write CloseAccountRow = "queries/close_account.sql": (&'a str) -> ();
    write EndParty = "queries/end_party.sql": (&'a str) -> (String);
    read HeldCases = "queries/held_cases.sql": () -> (String);
    read Covered = "queries/covered.sql": (&'a str) -> (bool);
    read Preview = "queries/preview.sql": (&'a str) -> (Option<String>);
    read KeepList = "queries/keep_list.sql": () -> (String, bool);
    write TakeDeletions = "queries/take_deletions.sql": (i64, i32) -> (String, String, String);
    read StepsDone = "queries/steps_done.sql": (&'a str) -> (String, String);
    write PutStep = "queries/put_step.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    write NoteUnneeded = "queries/note_unneeded.sql": (&'a str) -> (i64);
    write Certify = "queries/certify.sql": (&'a str, RowId) -> (String);
    write AddIncident = "queries/add_incident.sql": (RowId, At, &'a [String], Option<i64>, &'a [u8], Option<&'a [u8]>, &'a str, Option<&'a [u8]>, i64, bool) -> ();
    write OpenSteps = "queries/open_steps.sql": (&'a str, &'a str) -> (String, String, At);
    read Incident = "queries/incident.sql": (&'a str) -> (String, Vec<u8>, Option<Vec<u8>>, String, i64, bool);
    lock(30) LockIncident = "queries/lock_incident.sql": (&'a [RowId]) -> (RowId);
    write UpdateIncidentRow = "queries/update_incident.sql": (&'a str, &'a str, &'a [String], Option<i64>, Option<&'a [u8]>, Option<&'a [u8]>, Option<At>, Option<&'a str>, Option<&'a [u8]>, &'a str, bool) -> ();
    read IncidentMeta = "queries/incident_meta.sql": (&'a str) -> (String, Vec<String>, Option<Vec<u8>>);
    write SendStep = "queries/send_step.sql": (&'a str, &'a str, &'a str, At, &'a [u8]) -> ();
    write OpenReceivers = "queries/open_receivers.sql": (&'a str, &'a [String], &'a [i32]) -> (String, At);
    read ReceiverTold = "queries/receiver_told.sql": (&'a str, &'a str) -> (bool, At, Option<String>);
    write TellReceiver = "queries/tell_receiver.sql": (&'a str, &'a str, At, &'a [u8]) -> ();
    write LeadIncident = "queries/lead_incident.sql": (&'a str, &'a str) -> ();
    read OpenStepCount = "queries/open_step.sql": (&'a str) -> (i64);
    read StepSent = "queries/step_sent.sql": (&'a str, &'a str, &'a str) -> (bool);
    read ListIncidentRows = "queries/list_incidents.sql": (Option<&'a str>, Option<&'a str>, i64) -> (String, Vec<u8>, Option<Vec<u8>>, String, i64, bool);
    write PutAffected = "queries/put_affected.sql": (&'a str, &'a [u8]) -> ();
    read Affected = "queries/affected.sql": (&'a str) -> (Vec<u8>);
    write CountAffected = "queries/count_affected.sql": (&'a str, i64) -> ();
    read GuardianParties = "queries/guardian_parties.sql": (Option<&'a str>, i64) -> (String);
    write Grown = "queries/grown.sql": (&'a [String], i64) -> (i64);
    read RetentionDays = "queries/retention_days.sql": () -> (String, i32);
}
