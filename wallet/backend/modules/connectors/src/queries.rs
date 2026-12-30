// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "connector", list = ALL;
    write PutRegistration = "queries/put_registration.sql":
        (&'a str, &'a [String], &'a str, &'a [u8], &'a str, &'a str, &'a str, &'a [u8], &'a str, &'a str, &'a str) -> ();
    write DropOperations = "queries/drop_operations.sql": (&'a str) -> ();
    write PutOperations = "queries/put_operations.sql": (&'a str, &'a str) -> ();
    write AddHealth = "queries/add_health.sql": (&'a str, At) -> ();
    write SetUse = "queries/set_use.sql": (&'a str, &'a str, At) -> ();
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
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str, Option<i64>) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, Option<&'a str>) -> (String);
    write ReleaseKey = "queries/release_key.sql":
        (&'a str, &'a str, RowId) -> (String);
    read FindByKey = "queries/find_by_key.sql":
        (&'a str, RowId) -> (RowId, String, String, String, String, String);
    write InsertCall = "queries/insert_call.sql": (&'a str) -> ();
    read Used = "queries/used.sql": (RowId, &'a str, &'a str) -> (RowId);
    write Bind = "queries/bind.sql": (RowId, &'a str) -> ();
    write Settle = "queries/settle.sql": (RowId, &'a str) -> ();
    write AddAttempt = "queries/add_attempt.sql": (&'a str) -> ();
    write AnswerAttempt = "queries/answer_attempt.sql":
        (RowId, &'a str, i32, i64, &'a str, Option<&'a str>, bool) -> ();
    read Stale = "queries/stale.sql": (At, i64) -> (RowId, i32);
    write OpenItem = "queries/open_item.sql": (RowId, &'a str, &'a str, &'a str) -> ();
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
    read Route = "queries/route.sql": (&'a str, &'a str, At) -> (String, bool, bool);
    write Refuse = "queries/refuse.sql": (&'a str, &'a str, &'a str, At, i32) -> (i32);
    write LockMessage = "queries/lock_message.sql": (&'a str, &'a str) -> (String);
    read MessageRows = "queries/message_rows.sql":
        (&'a str, &'a str) -> (RowId, String, String, Option<Vec<u8>>);
    write Repeated = "queries/repeated.sql": (&'a str, &'a str) -> ();
    read CallbackSpecOf = "queries/callback_spec.sql": (&'a str, &'a str) -> (String, bool);
    write AddInbound = "queries/add_inbound.sql": (&'a str) -> ();
    write Claim = "queries/claim.sql": (RowId, At, At) -> (String);
    read InboundRow = "queries/inbound_row.sql": (RowId) -> (String, String, String, String,
        String, Option<RowId>, Option<Vec<String>>, i64);
    write InboundDone = "queries/inbound_done.sql": (RowId, bool, At, At) -> ();
    write SetAnswer = "queries/set_answer.sql": (&'a str, &'a str, &'a [u8]) -> ();
    read CallbacksDue = "queries/callbacks_due.sql": (At, i64) -> (RowId);
    write GiveUpMatching = "queries/give_up_matching.sql": (At, i64) -> (RowId, String);
    read ItemJson = "queries/item_json.sql": (RowId) -> (Option<String>);
    lock(30) LockItem = "queries/lock_item.sql": (&'a [RowId]) -> (RowId);
    read FindItem = "queries/find_item.sql": (RowId) -> (String, String, String, String);
    write DecideItem = "queries/decide_item.sql":
        (RowId, &'a str, &'a str, &'a str, At, Option<At>) -> ();
    read ListItems = "queries/list_items.sql": (Option<&'a str>, Option<&'a str>,
        Option<&'a str>, Option<At>, Option<RowId>, i64) -> (RowId, Option<String>);
    write ItemMatch = "queries/item_match.sql": (RowId, RowId, At) -> ();
    write ItemDismiss = "queries/item_dismiss.sql": (RowId) -> ();
    write ItemInform = "queries/item_inform.sql": (RowId, At) -> ();
    write RepeatCallback = "queries/repeat_callback.sql": (RowId, At) -> ();
    write PlaceFile = "queries/place_file.sql": (RowId, &'a str) -> (String);
    write StartFiles = "queries/start_files.sql": () -> (i32);
    read FileSpecs = "queries/file_specs.sql": (&'a str) -> (Option<String>, Option<bool>);
    read EarlierLines = "queries/earlier_lines.sql": (RowId) -> (RowId, Option<Vec<String>>);
    write Translated = "queries/translated.sql":
        (&'a str, &'a str, &'a str) -> (Option<String>, Option<bool>);
    write RecordAttempt = "queries/record_attempt.sql": (RowId, &'a str, i32, &'a str) -> ();
    read Masked = "queries/masked.sql": (RowId, &'a str, i32) -> (Option<String>);
    read IsAssistant = "queries/is_assistant.sql": (&'a str) -> (String);
    write PutCredential = "queries/put_credential.sql": (&'a str, &'a str) -> ();
    write StepDown = "queries/step_down.sql": (&'a str, &'a str, &'a str) -> ();
    read CredentialJson = "queries/credential_json.sql":
        (&'a str, &'a str, Option<&'a str>) -> (Option<String>);
    write TellCredential = "queries/tell_credential.sql": (&'a str, &'a str, &'a str, i32) -> ();
    read CredentialWait = "queries/credential_wait.sql": (&'a str, At) -> (String);
    write PutTarget = "queries/put_target.sql": (&'a str) -> ();
    read FindTarget = "queries/find_target.sql": (&'a str) -> (String, String, String, RowId);
    write SetTarget = "queries/set_target.sql": (&'a str, &'a str, At, RowId) -> ();
    read TargetJson = "queries/target_json.sql": (&'a str) -> (Option<String>);
    read TargetState = "queries/target_state.sql":
        (&'a str) -> (String, String, String, i64, bool, Option<i64>);
    read OpenWork = "queries/open_work.sql":
        (&'a str, At) -> (Option<i32>, Option<i32>, Option<i32>, Option<bool>);
    read Outgoing = "queries/outgoing.sql": (&'a str) -> (String);
    read PaymentDaily = "queries/payment_daily.sql": (&'a str) -> (bool);
    read FileRequests = "queries/file_requests.sql": (&'a str, &'a str, At, i64) -> (RowId);
    write AddOutgoing = "queries/add_outgoing.sql": (RowId, &'a str, &'a str, &'a str, i64) -> ();
    write SentFile = "queries/sent_file.sql": (&'a str, &'a str, At) -> ();
    write ExpectFile = "queries/expect_file.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str, At) -> ();
    read KnownFile = "queries/known_file.sql":
        (&'a str, &'a str, Option<&'a str>, &'a str) -> (RowId);
    write ReceiveExpected = "queries/receive_expected.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, &'a [String], At, i64) -> (RowId);
    write AddFile = "queries/add_file.sql": (RowId, &'a str, &'a str, &'a str, &'a str,
        Option<&'a str>, &'a [String], At, i64, Option<&'a str>) -> ();
    read FilesIn = "queries/files_in.sql": (&'a str, i64) -> (RowId);
    read FindFile = "queries/find_file.sql": (RowId) -> (String, String, String, String,
        Option<String>, Option<Vec<String>>, i64, String, i64, i64, i64);
    write AdvanceFile = "queries/advance_file.sql": (RowId, i64, i64) -> ();
    write FileProcessedRow = "queries/file_processed.sql": (RowId, At, &'a [String]) -> ();
    write LateFiles = "queries/late_files.sql": (At, i64) -> (RowId, String, String, i64, i64);
    read FileJson = "queries/file_json.sql": (RowId) -> (Option<String>);
    read ListFilesQuery = "queries/list_files.sql": (Option<&'a str>, Option<&'a str>,
        Option<&'a str>, Option<&'a str>, Option<RowId>, i64) -> (RowId, Option<String>);
    write SkipFiles = "queries/skip_files.sql": (RowId) -> ();
    write FileState = "queries/file_state.sql": (RowId, &'a str, &'a str) -> ();
    read Due = "queries/due.sql": (At, i64) -> (RowId);
    write ReadBrought = "queries/read_brought.sql": (RowId, &'a str) -> (String);
    write AddReport = "queries/add_report.sql": (RowId, &'a str, At) -> ();
    read FindReport = "queries/find_report.sql": (RowId) -> (Option<String>);
    read SameReport = "queries/same_report.sql": (RowId, &'a str) -> (bool);
    read ListReportsQuery = "queries/list_reports.sql":
        (Option<&'a str>, Option<RowId>, i64) -> (RowId, Option<String>);
    read ListConnectorsQuery = "queries/list_connectors.sql":
        (Option<&'a str>, Option<&'a str>, i64) -> (String, Option<String>);
    read ListCallsQuery = "queries/list_calls.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<At>,
            Option<At>, Option<RowId>, Option<&'a str>, i64) -> (RowId, Option<String>);
    read ProvingReport = "queries/proving_report.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a [String]) -> (RowId, Option<String>);
    write InForce = "queries/in_force.sql": (&'a str) -> (String, String);
    read ActiveTypes = "queries/active_types.sql": () -> (String);
}
