// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

/// Category, currency, sum and number of the lines.
pub(crate) type Group = (Option<String>, Option<String>, Option<i64>, i64);

/// One line of a run: place, day, category, currency, amount, records, person, detail.
pub(crate) type LineRow = (
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    i64,
    Option<String>,
    Option<String>,
);

kit_db::queries! {
    module = "report", list = ALL;
    write ApplyFact = "queries/apply_fact.sql":
        (&'a str, &'a str, i64, &'a str, &'a str, Option<&'a str>, Option<i64>,
         Option<&'a str>, Option<&'a str>) -> (String);
    read Totals = "queries/totals.sql":
        (&'a str, &'a str, &'a str) -> (String, Option<String>, Option<i64>, i64);
    write Cover = "queries/cover.sql": (&'a str, i64, bool) -> ();
    write MarkFilled = "queries/mark_filled.sql": (&'a str, &'a str, i64) -> ();
    read DbClock = "queries/db_clock.sql": () -> (i64);
    write Rebuild = "queries/rebuild.sql": (&'a str, &'a str, i64, &'a str) -> (i64);
    read SetAsOf = "queries/set_as_of.sql": (&'a str) -> (i64);
    read FilledDays = "queries/filled_days.sql":
        (&'a str, &'a str, &'a str) -> (Option<bool>, Option<i64>);
    read PeriodFits = "queries/period_fits.sql": (&'a str, &'a str, &'a str) -> (bool);
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a Vec<u8>) -> (bool, bool, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str) -> ();
    write InsertRun = "queries/insert_run.sql":
        (RowId, &'a str, &'a Vec<u8>, &'a Vec<u8>, &'a str, i64) -> ();
    read ScheduledBefore = "queries/scheduled_before.sql": (&'a Vec<u8>) -> (bool);
    read LiveRun = "queries/live_run.sql": (&'a Vec<u8>) -> (RowId);
    read GetRun = "queries/get_run.sql": (RowId) -> (String);
    read ListRuns = "queries/list_runs.sql": (Option<RowId>, i64) -> (String);
    write InsertRequest = "queries/insert_request.sql":
        (RowId, &'a str, i64, bool, Option<Vec<u8>>) -> ();
    write CancelRun = "queries/cancel_run.sql": (RowId, &'a str) -> ();
    write Claim = "queries/claim.sql": (i64, i32, i64, i32) -> (RowId, String, i32);
    write Snapshot = "queries/snapshot.sql":
        (RowId, &'a str, &'a str, &'a str, bool, bool, bool, bool, bool, Option<&'a str>,
         Option<&'a str>) -> ();
    write SetDataTime = "queries/set_data_time.sql": (RowId, i32, i64) -> ();
    read Lines = "queries/lines.sql": (RowId, i64)
        -> (i64, Option<String>, Option<String>, Option<String>, Option<i64>, i64,
            Option<String>, Option<String>);
    read LineTotals = "queries/line_totals.sql":
        (RowId) -> (Option<String>, Option<String>, Option<i64>, i64);
    read CheckLines = "queries/check_lines.sql":
        (RowId, &'a str, Option<&'a str>) -> (i64, Option<i64>);
    read PreviousRun = "queries/previous_run.sql": (RowId) -> (RowId, Vec<u8>);
    write InsertDifference = "queries/insert_difference.sql": (RowId, RowId) -> ();
    write FinishRun = "queries/finish_run.sql":
        (RowId, i32, &'a Vec<u8>, i64, i64, i32, &'a str, i64, Option<RowId>, i64) -> ();
    write StopRun = "queries/stop_run.sql": (RowId, i32, &'a str, &'a str) -> ();
    write ExpireRuns = "queries/expire_runs.sql": (i64, Option<i64>) -> ();
    read Unremoved = "queries/unremoved.sql": () -> (RowId, Option<String>, Option<i32>);
    write AddPart = "queries/add_part.sql":
        (RowId, i32, i32, &'a str, &'a Vec<u8>, i64) -> ();
    read Part = "queries/part.sql": (&'a str, i32) -> (String, Vec<u8>);
    read PartsOf = "queries/parts_of.sql": (&'a str) -> (RowId, i32, i32, String);
    read UnwantedParts = "queries/unwanted_parts.sql": (i64) -> (RowId, i32, i32, String);
    write DropPart = "queries/drop_part.sql": (RowId, i32, i32) -> ();
    write FileGone = "queries/file_gone.sql": (RowId) -> ();
    write TakeLease = "queries/take_lease.sql": (&'a str, i64, i64, RowId) -> ();
    write EndLease = "queries/end_lease.sql": (&'a str, RowId) -> ();
    read PendingNotices = "queries/pending_notices.sql": (Option<RowId>) -> (String);
    write Notified = "queries/notified.sql": (RowId) -> ();
    read LastNight = "queries/last_night.sql": () -> (Option<String>);
    write NightDone = "queries/night_done.sql": (&'a str) -> ();
    write InsertDownload = "queries/insert_download.sql":
        (RowId, &'a str, RowId, i32, i64, &'a Vec<u8>) -> ();
    read Downloaded = "queries/downloaded.sql": (RowId, Option<&'a str>) -> (i64);
    write InsertSent = "queries/insert_sent.sql": (RowId, &'a Vec<String>) -> ();
    write AddObligation = "queries/add_obligation.sql":
        (RowId, &'a str, i64, &'a str, i64) -> ();
    read GetSubmission = "queries/get_submission.sql": (RowId) -> (String);
    read ListSubmissions = "queries/list_submissions.sql": (Option<RowId>, i64) -> (String);
    read Unsent = "queries/unsent.sql": (Option<RowId>) -> (String);
    lock(20) LockSubmission = "queries/lock_submission.sql": (&'a [RowId]) -> (RowId);
    write Prepare = "queries/prepare.sql": (RowId, RowId, &'a Vec<u8>, &'a str) -> ();
    write Approve = "queries/approve.sql": (RowId, &'a str) -> ();
    write StartSending = "queries/start_sending.sql":
        (RowId, i64, &'a str, &'a str, Option<Vec<u8>>) -> ();
    write Receipt = "queries/receipt.sql": (RowId, &'a str, i64) -> ();
    write NotSent = "queries/not_sent.sql": (RowId) -> ();
    write MarkAlerted = "queries/mark_alerted.sql": (RowId) -> ();
    write Erase = "queries/erase.sql": (&'a str, &'a Vec<u8>, &'a str, i64) -> (i64);
    read LastGlDay = "queries/last_gl_day.sql": () -> (Option<String>);
    read BlockedGl = "queries/blocked_gl.sql": () -> (String);
    write PutGl = "queries/put_gl.sql":
        (&'a str, &'a str, &'a Vec<u8>, Option<i32>, Option<Vec<u8>>, Option<i32>) -> ();
    write PutGlLines = "queries/put_gl_lines.sql": (&'a str, &'a str) -> ();
    read UnalertedGl = "queries/unalerted_gl.sql": () -> (String);
    write GlAlerted = "queries/gl_alerted.sql": (&'a str) -> ();
    read DueGl = "queries/due_gl.sql":
        (Option<&'a str>) -> (String, String, Vec<u8>, bool, Option<i64>);
    write GlSent = "queries/gl_sent.sql": (&'a str, &'a str) -> ();
    write GlTried = "queries/gl_tried.sql": (&'a str, i64, bool) -> ();
    read GetGl = "queries/get_gl.sql": (&'a str) -> (String, String, Option<String>);
    write RepeatGl = "queries/repeat_gl.sql": (&'a str) -> ();
    read ListDeliveries = "queries/list_deliveries.sql":
        (Option<&'a str>, Option<&'a str>, i64)
        -> (String, String, String, String, Option<String>);
    read WarehouseDay = "queries/warehouse_day.sql": (&'a str) -> (String, String);
    read WarehouseDays = "queries/warehouse_days.sql": () -> (String);
    write TakeExtract = "queries/take_extract.sql": (&'a str) -> (i64);
    read ExtractLines = "queries/extract_lines.sql": (i64)
        -> (i64, String, String, Option<String>, String, String, Option<String>, Option<i64>,
            String);
    write ExtractStored = "queries/extract_stored.sql": (i64) -> ();
    read Unlisted = "queries/unlisted.sql": () -> (String);
    write PutBatches = "queries/put_batches.sql": (&'a str, &'a str) -> ();
    write MarkListed = "queries/mark_listed.sql": (&'a str, &'a Vec<String>) -> ();
    read DueBatches = "queries/due_batches.sql":
        () -> (String, String, i32, Vec<u8>, bool, Option<i64>);
    write BatchSent = "queries/batch_sent.sql": (&'a str, &'a str, i32, &'a str) -> ();
    write BatchTried = "queries/batch_tried.sql": (&'a str, &'a str, i32, i64, bool) -> ();
    write RepeatWarehouse = "queries/repeat_warehouse.sql": (&'a str) -> ();
    read Balances = "queries/balances.sql": () -> (String, Option<String>, Option<i64>);
    read BalancesTime = "queries/balances_time.sql": () -> (i64);
    read PaymentTotals = "queries/payment_totals.sql":
        (&'a str) -> (Option<String>, String, i64, Option<i64>, i64);
    read PaymentGroups = "queries/payment_groups.sql":
        (&'a str) -> (Option<String>, String, i64, Option<i64>, i64);
    write TakeNumber = "queries/take_number.sql": (i32) -> (i32);
    write InsertSar = "queries/insert_sar.sql":
        (RowId, &'a str, i32, i32, &'a str, &'a Vec<String>, i64, &'a Vec<u8>, &'a Vec<u8>,
         &'a str, &'a Vec<u8>, i64) -> ();
    read GetSar = "queries/get_sar.sql": (RowId) -> (String);
    read UnsentSar = "queries/unsent_sar.sql": (Option<RowId>) -> (String);
    lock(30) LockSar = "queries/lock_sar.sql": (&'a [RowId]) -> (RowId);
    write ApproveSar = "queries/approve_sar.sql": (RowId, &'a str) -> ();
    write StartSar = "queries/start_sar.sql": (RowId, i64, &'a str) -> ();
    write ReceiveSar = "queries/receive_sar.sql": (RowId, &'a str, i64) -> ();
    write SarNotSent = "queries/sar_not_sent.sql": (RowId) -> ();
    write SarAlerted = "queries/sar_alerted.sql": (RowId) -> ();
    read SarContent = "queries/sar_content.sql": (RowId) -> (Vec<u8>);
    read UntoldSar = "queries/untold_sar.sql": () -> (RowId, String);
    write SarTold = "queries/sar_told.sql": (RowId) -> ();
    write FillCash = "queries/fill_cash.sql":
        (&'a str, i32, &'a [String], &'a [i64], &'a [i64], i64) -> (i64);
    read YearlyReady = "queries/yearly_ready.sql": () -> (Option<i32>, Option<String>);
    read YearlyLines = "queries/yearly_lines.sql": (i32) -> (String, String, String, i64);
    write YearlySent = "queries/yearly_sent.sql": (&'a [String], i32) -> ();
    write Overdue = "queries/overdue.sql": (i64) -> (RowId, String, i64);
    write Remind = "queries/remind.sql": (i64) -> (String);
}
