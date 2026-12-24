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
}
