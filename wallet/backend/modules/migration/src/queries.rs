// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

type RunRow = (
    String,
    String,
    String,
    bool,
    i32,
    bool,
    i32,
    String,
    String,
    String,
    bool,
    i64,
);
type Sealed = Option<Vec<u8>>;

kit_db::queries! {
    module = "migration", list = ALL;
    lock(10) LockRun = "queries/lock_run.sql": (&'a [RowId]) -> (String, String, String, bool, i32, bool, i32, String, String, String, bool, i64);
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a [u8], &'a str) -> (String);
    write InsertRun = "queries/insert_run.sql": (RowId, &'a str, &'a str, &'a str, &'a str, &'a str, bool, &'a str, Option<RowId>) -> ();
    read RunExists = "queries/run_exists.sql": (RowId) -> (bool);
    write InsertTotals = "queries/insert_totals.sql": (RowId, &'a str) -> ();
    read RunView = "queries/run_view.sql": (RowId) -> (String, Option<RowId>);
    read ListRuns = "queries/list_runs.sql": (Option<RowId>, i64) -> (RowId);
    write SetState = "queries/set_state.sql": (RowId, &'a str, Option<&'a str>) -> ();
    write Attempt = "queries/attempt.sql": (RowId) -> ();
    write Approve = "queries/approve.sql": (RowId, &'a str) -> ();
    write Accept = "queries/accept.sql": (RowId, &'a str) -> ();
    write NewGeneration = "queries/new_generation.sql": (RowId, &'a str, &'a str) -> ();
    read Quality = "queries/quality.sql": (RowId) -> (String);
    read Startable = "queries/startable.sql": (RowId) -> (bool, bool, bool);
    write AddProof = "queries/add_proof.sql": (RowId, &'a str) -> ();
    read TotalsMatch = "queries/totals_match.sql": (RowId) -> (bool);
    read LastUpload = "queries/last_upload.sql": (RowId, &'a str) -> (i32, i32, i64, String, i64, i32, bool);
    write AddUpload = "queries/add_upload.sql": (RowId, &'a str, i32, i32, i64, &'a str, i64, bool) -> ();
    write ExtendUpload = "queries/extend_upload.sql": (RowId, &'a str, i32, i64, bool) -> ();
    write AddPart = "queries/add_part.sql": (RowId, &'a str, i32, i32, i64, &'a [u8]) -> ();
    read Parts = "queries/parts.sql": (RowId, &'a str, i32) -> (i32, Sealed);
    write DropParts = "queries/drop_parts.sql": (RowId, &'a str, i32) -> ();
    write SetFile = "queries/set_file.sql": (RowId, &'a str, i32, &'a str, &'a str, i64) -> ();
    read Uploads = "queries/uploads.sql": (RowId) -> (String, i32, bool, String);
    write AddLines = "queries/add_lines.sql": (RowId, i32, &'a str) -> ();
    write AddRejections = "queries/add_rejections.sql": (RowId, i32, &'a str) -> ();
    write AddMatches = "queries/add_matches.sql": (RowId, i32, &'a str) -> ();
    write ZeroFigures = "queries/zero_figures.sql": (RowId, &'a str) -> ();
    write AddFigures = "queries/add_figures.sql": (RowId, &'a str, &'a str) -> ();
    read PostedSums = "queries/posted_sums.sql": (RowId) -> (String, i64, i64);
    read Imported = "queries/imported.sql": (&'a str, &'a str) -> (String, String, String, String);
    read Pending = "queries/pending.sql": (RowId, i32, i64, bool) -> (i16, String, i32, String, String, Sealed, String, String, String);
    write AddControls = "queries/add_controls.sql": (RowId, &'a str) -> ();
    read SumsMatch = "queries/sums_match.sql": (RowId, bool) -> (bool);
    write RaiseItems = "queries/raise_items.sql": (RowId, i32, &'a str) -> ();
    write ReopenItem = "queries/reopen_item.sql": (&'a str) -> ();
    write WithdrawItem = "queries/withdraw_item.sql": (&'a str) -> ();
    write WithdrawItems = "queries/withdraw_items.sql": (RowId) -> ();
    read UnsentItems = "queries/unsent_items.sql": () -> (String, RowId, String, bool);
    write MarkSent = "queries/mark_sent.sql": (&'a str, bool) -> ();
    read Accepted = "queries/accepted.sql": () -> (RowId);
    write MarkTaken = "queries/mark_taken.sql": (RowId, i32, i16, i32) -> ();
    write BatchFailures = "queries/batch_failures.sql": (RowId, i32) -> ();
    write SetPaused = "queries/set_paused.sql": (RowId, bool) -> ();
    write SetRolling = "queries/set_rolling.sql": (RowId, bool) -> ();
    read BuiltUpon = "queries/built_upon.sql": (RowId) -> (bool);
    read Rolling = "queries/rolling.sql": () -> (RowId);
    read Created = "queries/created.sql": (RowId) -> (i16, String, String, String);
    read ToReverse = "queries/to_reverse.sql": (RowId, i64) -> (String, String, i64, i64);
    write MarkReversed = "queries/mark_reversed.sql": (RowId, &'a str) -> ();
    write MarkRemoved = "queries/mark_removed.sql": (RowId, &'a str) -> ();
    write RemoveRest = "queries/remove_rest.sql": (RowId) -> ();
    read Eligible = "queries/eligible.sql": (&'a str) -> (bool);
    write AddSwitch = "queries/add_switch.sql": (&'a str, i64, RowId) -> ();
    lock(20) LockSwitch = "queries/lock_switch.sql": (&'a [RowId]) -> (String, bool, bool, i64, i64, RowId);
    read ViewSwitch = "queries/view_switch.sql": (&'a str) -> (String, bool, bool, i64, i64);
    write BeginSwitch = "queries/begin_switch.sql": (&'a str, RowId, i64) -> ();
    write CommitSwitch = "queries/commit_switch.sql": (&'a str, RowId, i64, i64) -> ();
    write FailSwitch = "queries/fail_switch.sql": (&'a str, RowId) -> ();
    write SetReturning = "queries/set_returning.sql": (&'a str, bool, bool) -> ();
    write CommitReturn = "queries/commit_return.sql": (&'a str) -> ();
    write SetTold = "queries/set_told.sql": (&'a str, &'a str) -> ();
    read OpenSwitches = "queries/open_switches.sql": () -> (String, String, bool, i64, RowId);
    write CloseOld = "queries/close_old.sql": (i64, bool) -> ();
    read SwitchedInRun = "queries/switched_in_run.sql": (RowId) -> (bool);
    write AddNotice = "queries/add_notice.sql": (&'a str, i64) -> ();
    read NoticeAt = "queries/notice_at.sql": (&'a str) -> (i64);
    read TargetsTaken = "queries/targets_taken.sql": (&'a str, &'a str) -> (String);
    write RecordLines = "queries/record_lines.sql": (RowId, i32, &'a str) -> ();
    write AddImported = "queries/add_imported.sql": (&'a str, RowId, &'a str) -> ();
    write UpdateImported = "queries/update_imported.sql": (&'a str, RowId, &'a str) -> ();
    write ReserveOpenings = "queries/reserve_openings.sql": (&'a str, RowId, &'a str) -> ();
    read Openings = "queries/openings.sql": (&'a str, &'a str) -> (String, RowId, String, i64, i64, bool, bool);
    write MarkPosted = "queries/mark_posted.sql": (&'a str, &'a str) -> ();
    write AddHistory = "queries/add_history.sql": (&'a str, RowId, &'a str) -> ();
    write AddOldCodes = "queries/add_old_codes.sql": (&'a str, RowId, &'a str, i32) -> ();
    read OldCodes = "queries/old_codes.sql": (&'a str, &'a str) -> (String, String, String);
    read OldCode = "queries/old_code.sql": (&'a [u8]) -> (String, String, At);
    write Checkpoint = "queries/checkpoint.sql": (RowId, i64) -> ();
    write SetSafeguarded = "queries/set_safeguarded.sql": (RowId, &'a str) -> ();
    read Balanced = "queries/balanced.sql": (RowId) -> (bool);
    read Resumable = "queries/resumable.sql": () -> (RowId);
    read Signing = "queries/signing.sql": (RowId) -> (String, i64, i64, bool);
    write AddSignature = "queries/add_signature.sql": (RowId, &'a str, &'a str) -> ();
    write Explain = "queries/explain.sql": (RowId, &'a str) -> ();
    read MatchRow = "queries/match_row.sql": (RowId) -> (RowId, i32, String, String, String, String);
    read PartyTaken = "queries/party_taken.sql": (RowId, i32, &'a str) -> (bool);
    write Decide = "queries/decide.sql": (RowId, &'a str, Option<&'a str>, Option<&'a str>) -> ();
    read ListMatches = "queries/list_matches.sql": (RowId, Option<RowId>, i64) -> (RowId, String);
    read MatchView = "queries/match_view.sql": (RowId) -> (RowId, String);
    read Rejections = "queries/rejections.sql": (RowId, i16, i32, &'a str, &'a str, i64) -> (i16, String, i32, String, String);
    write PurgeParts = "queries/purge_parts.sql": (i32) -> ();
    write PurgeLines = "queries/purge_lines.sql": (i32) -> ();
    write PurgeFiles = "queries/purge_files.sql": (i32) -> ();
    lock(30) LockRollout = "queries/lock_rollout.sql": (&'a [RowId]) -> (bool);
    read WaveRow = "queries/wave_row.sql": (i16) -> (String, i32);
    read ListWaveRows = "queries/list_waves.sql": (i16, i64) -> (i16, String, i32);
    write PlanWaveRow = "queries/plan_wave.sql": (i16, &'a str, i32, i32, i32, i32, i32, i32) -> ();
    read WaveReady = "queries/wave_ready.sql": (i16) -> (bool);
    write DecideWave = "queries/decide_wave.sql": (i16, &'a str, &'a str, Option<&'a str>, &'a str) -> ();
    write SetWave = "queries/set_wave.sql": (i16, &'a str) -> ();
    write SetHalted = "queries/set_halted.sql": (bool, Option<i16>, Option<&'a str>) -> ();
    read RunningWave = "queries/running_wave.sql": () -> (i16, String, String);
    read PointRole = "queries/point_role.sql": (&'a str) -> (String);
    write SignPoint = "queries/sign_point.sql": (&'a str, &'a str, &'a str, &'a str, &'a str) -> ();
    read LaunchList = "queries/launch_list.sql": (i16, &'a str, i64) -> (i16, String, bool);
    write AddReading = "queries/add_reading.sql": (Option<i64>, Option<i64>, Option<i32>, Option<i32>, Option<i32>, Option<i32>) -> ();
    read PendingAlert = "queries/pending_alert.sql": () -> (i16, String);
    write ClearAlert = "queries/clear_alert.sql": (i16, &'a str) -> ();
    read Unplaced = "queries/unplaced.sql": (i64) -> (String);
    write PlaceMembers = "queries/place_members.sql": (&'a str) -> ();
    read Uninvited = "queries/uninvited.sql": (i64) -> (String, i16);
    write MarkInvited = "queries/mark_invited.sql": (&'a str, i16) -> ();
    read MaySwitch = "queries/may_switch.sql": (&'a str) -> (bool);
    read ModeRun = "queries/mode_run.sql": (RowId) -> (String, String, String, String);
    read ModeState = "queries/mode_state.sql": (RowId) -> (String, RowId);
    write BeginMode = "queries/begin_mode.sql": (RowId, RowId, &'a str, &'a str) -> ();
    write AddBefore = "queries/add_before.sql": (RowId, RowId, &'a str) -> ();
    write AddAfter = "queries/add_after.sql": (RowId, RowId, &'a str) -> ();
    read ModeAgrees = "queries/mode_agrees.sql": (RowId, RowId) -> (bool);
    write SetMode = "queries/set_mode.sql": (RowId, RowId, &'a str) -> ();
    write AddExport = "queries/add_export.sql": (RowId, RowId, i32) -> ();
    read ExportExists = "queries/export_exists.sql": (RowId) -> (bool);
    read ExportRow = "queries/export_row.sql": (RowId) -> (String, i64, String, String);
    write Delivered = "queries/delivered.sql": (RowId, &'a str, &'a str) -> ();
    write ConfirmExport = "queries/confirm_export.sql": (RowId, &'a str, &'a str, &'a str, i64) -> (bool);
    write Erased = "queries/erased.sql": (RowId, i64) -> ();
    read WaitingExports = "queries/waiting_exports.sql": () -> (RowId, String, bool);
    read MayErase = "queries/may_erase.sql": (i64) -> (bool);
    read Invited = "queries/invited.sql": (&'a str) -> (bool);
    write AddReport = "queries/add_report.sql": (i32) -> ();
    read UnsentReports = "queries/unsent_reports.sql": () -> (String, Option<i32>, Option<i32>, Option<i64>, Option<i32>);
    write MarkReported = "queries/mark_reported.sql": (&'a str) -> ();
}

pub(crate) type Row = RunRow;
