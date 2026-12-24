// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queries on the table of the jobs, which every module has.

use kit_db::{At, Digest, RowId, Trace};

kit_db::shared_queries! {
    list = shared_checks;
    /// Adds a job.
    write AddJob = "queries/add_job.sql": (&'a str, &'a str, &'a [u8], Trace, At) -> (RowId);
    /// Adds an entry to the list of failed jobs.
    write AddFailure = "queries/add_failure.sql":
        (&'a str, &'a str, &'a [u8], Trace, &'a str) -> (RowId);
    /// Adds several entries to the list of failed jobs.
    write AddFailures = "queries/add_failures.sql":
        (&'a str, Trace, &'a [&'a str], &'a [&'a str]) -> (RowId);
    /// What a job was given, and its state.
    read FindJob = "queries/find_job.sql": (&'a str, &'a str) -> (Vec<u8>, String);
    /// Holds the row of a job that is not done.
    write TouchJob = "queries/touch_job.sql": (&'a str, &'a str) -> ();
    /// Ends a job whose reason is gone.
    write SettleJob = "queries/settle_job.sql": (&'a str, &'a str) -> ();
    /// Takes a job that is due.
    take TakeJob = "queries/take_job.sql": (&'a [&'a str], &'a [&'a str], &'a [At], At) ->
        (RowId, String, String, Vec<u8>, Trace, i32, i64, Digest);
    /// Keeps a job.
    write HoldJob = "queries/hold_job.sql": (RowId, i64, At) -> ();
    /// Completes a job.
    write FinishJob = "queries/finish_job.sql": (RowId, i64) -> ();
    /// Notes that an attempt did not succeed.
    write RefuseJob = "queries/refuse_job.sql": (RowId, i64, &'a str, Option<At>) -> ();
    /// What became of a job.
    read FindState = "queries/find_state.sql": (RowId) -> (String, i64);
    /// The list of failed jobs.
    read FindFailed = "queries/find_failed.sql":
        (RowId) -> (RowId, String, String, i32, String, At);
    /// Tries failed jobs again.
    take RepeatFailed = "queries/repeat_failed.sql": (Option<RowId>, Option<&'a str>) -> (RowId);
    /// Removes old jobs.
    take ForgetJobs = "queries/forget_jobs.sql": () -> (RowId);
}
