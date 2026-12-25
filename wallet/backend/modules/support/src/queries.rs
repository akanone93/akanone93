// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "support", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, i32, &'a [u8]) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, i32, &'a [u8], &'a [u8]) -> ();
    write RateArticle = "queries/rate_article.sql": (&'a str, i32, RowId, &'a str, bool) -> ();
    write NoteMiss = "queries/note_miss.sql": (&'a str, &'a str) -> ();
    write Start = "queries/start.sql":
        (RowId, &'a str, RowId, &'a str, &'a str, &'a str, &'a str, i64) -> (String);
    read ConversationOf = "queries/conversation.sql": (RowId, i64) ->
        (RowId, String, RowId, String, String, String, String, Option<String>, String, At, i64, Option<String>, bool);
    read Conversations = "queries/conversations.sql": (&'a [RowId], i64) ->
        (RowId, String, RowId, String, String, String, String, Option<String>, String, At, i64, Option<String>, bool);
    lock(10) LockConversation = "queries/lock_conversation.sql": (&'a [RowId]) -> (RowId);
    write WriteTurn = "queries/write_turn.sql": (RowId, &'a str, bool) -> (i32, At);
    write InsertMessage = "queries/insert_message.sql":
        (RowId, i32, RowId, &'a str, Option<&'a [u8]>, Option<RowId>, At) -> ();
    write Claim = "queries/claim.sql": (RowId, i64, &'a str, i64) -> ();
    write HandOverTo = "queries/hand_over.sql": (RowId, i64, &'a str, &'a str, i64) -> ();
    write InsertHandover = "queries/insert_handover.sql":
        (RowId, RowId, &'a str, &'a str, &'a str, &'a [u8]) -> ();
    read Handovers = "queries/handovers.sql": (RowId) -> (RowId, String, Vec<u8>, At);
    write Solve = "queries/solve.sql": (RowId) -> ();
    read ListOwn = "queries/list_own.sql": (&'a str, Option<&'a str>, RowId) -> (RowId);
    read ListStaff = "queries/list_staff.sql": (&'a [&'a str], Option<&'a str>, RowId) -> (RowId);
    read ListParty = "queries/list_party.sql": (RowId, Option<&'a str>, RowId) -> (RowId);
    read Messages = "queries/messages.sql": (RowId, i32) ->
        (RowId, i32, String, Option<Vec<u8>>, At, Option<RowId>, Option<String>, Option<String>, Option<i64>, Option<String>);
    read WaitMedian = "queries/wait_median.sql": (&'a str, i64) -> (Option<i64>);
    read FindUpload = "queries/find_upload.sql": (RowId, RowId) ->
        (RowId, String, Option<String>, Option<String>, Option<i64>, Option<Vec<u8>>);
    read CountFiles = "queries/count_files.sql": (RowId) -> (i64);
    write InsertAttachment = "queries/insert_attachment.sql": (RowId, RowId, RowId) -> ();
    write SetHead = "queries/set_head.sql": (RowId, &'a str, &'a str, i64, &'a [u8]) -> ();
    write PutPart = "queries/put_part.sql": (RowId, i32, RowId, i32, &'a [u8]) -> ();
    read PartSizes = "queries/part_sizes.sql": (RowId) -> (i32, i32);
    read Parts = "queries/parts.sql": (RowId) -> (RowId, Vec<u8>);
    write CompleteFile = "queries/complete_file.sql": (RowId) -> ();
    take TakeScan = "queries/take_scan.sql": (i64) ->
        (RowId, RowId, String, String, Vec<u8>);
    write Verdict = "queries/verdict.sql": (RowId, &'a str, &'a [u8], Option<&'a str>) -> ();
    write DropParts = "queries/drop_parts.sql": (&'a [RowId]) -> ();
    write Abandon = "queries/abandon.sql": () -> (RowId);
    read TakeUntold = "queries/take_untold.sql": () -> (RowId, RowId, RowId, Option<String>);
    write Told = "queries/told.sql": (&'a [RowId]) -> ();
    read LateScans = "queries/late_scans.sql": (i64) -> (RowId);
    write ScansAlerted = "queries/scans_alerted.sql": (&'a [RowId]) -> ();
    write SolveIdle = "queries/solve_idle.sql": (i64) -> (RowId);
    write CloseSolved = "queries/close_solved.sql": (i64) -> (RowId);
    write ReleaseClaims = "queries/release_claims.sql": (i64) -> ();
    write JoinAssistant = "queries/join_assistant.sql": (RowId, &'a str) -> ();
    write LeaveAssistant = "queries/leave_assistant.sql": (RowId, Option<i32>) -> ();
    write NotHelped = "queries/not_helped.sql": (RowId) -> ();
    take TakeTurn = "queries/take_turn.sql": () ->
        (RowId, RowId, String, String, String, String, i32);
    write ClaimTurn = "queries/claim_turn.sql": (RowId, i32, i64) -> ();
    write LateTurns = "queries/late_turns.sql": (i64) -> ();
    read History = "queries/history.sql": (RowId) -> (RowId, String, Vec<u8>);
    write QueueDesk = "queries/queue_desk.sql": (RowId, &'a str, i32) -> ();
    write QueueClosed = "queries/queue_closed.sql": (&'a [RowId]) -> ();
    take TakeDesk = "queries/take_desk.sql": (i64) -> (i64, RowId, String, i32);
    read DeskMessage = "queries/desk_message.sql": (RowId, i32) ->
        (RowId, String, Option<String>, Option<RowId>, Option<String>, Option<Vec<u8>>, Option<RowId>, Option<String>, Option<String>, String);
    write SetTicket = "queries/set_ticket.sql": (RowId, &'a str) -> ();
    write Delivered = "queries/delivered.sql": (i64) -> ();
    read LateDesk = "queries/late_desk.sql": (i64) -> (i64);
    write DeskAlerted = "queries/desk_alerted.sql": (&'a [i64]) -> ();
    read FindTicket = "queries/find_ticket.sql": (&'a str) -> (RowId, String);
    write NoteUpdate = "queries/note_update.sql": (RowId, &'a str, i64) -> ();
    write AdvanceDesk = "queries/advance_desk.sql": (RowId, i64) -> ();
    write StartCall = "queries/start_call.sql": (RowId, RowId, &'a str, &'a [u8], i64) -> (Option<At>);
    write UseCode = "queries/use_code.sql": (&'a [u8], &'a str, i64) -> (RowId, RowId);
    write NoteAttempt = "queries/note_attempt.sql": (RowId, &'a str) -> ();
    read WrongCodes = "queries/wrong_codes.sql": () -> (String, i64);
    write CodesAlerted = "queries/codes_alerted.sql": (&'a str,) -> ();
    write RegisterCall = "queries/register_call.sql": (RowId, RowId, &'a str, &'a str, i64) -> (At);
    write ServeCallback = "queries/serve_callback.sql": (RowId) -> ();
    read OpenCall = "queries/open_call.sql": (RowId, &'a str) -> (RowId);
    write AskConfirmation = "queries/ask_confirmation.sql": (RowId, &'a str, RowId, i64) -> (At);
    write AnswerConfirmation = "queries/answer_confirmation.sql": (RowId, RowId, &'a str, RowId) -> ();
    read ConfirmationOf = "queries/confirmation_of.sql": (RowId, RowId) -> (String, bool);
    read Calling = "queries/calling.sql": (RowId) -> (Option<At>);
    read Asked = "queries/asked.sql": (RowId) -> (RowId);
    write ExpireConfirmations = "queries/expire_confirmations.sql": () -> ();
    write RequestCallback = "queries/request_callback.sql": (RowId, RowId, At, At, &'a str) -> (String);
    write MissCallbacks = "queries/miss_callbacks.sql": (At) -> (RowId, RowId);
    read UnqueuedCallbacks = "queries/unqueued_callbacks.sql": () -> (RowId, RowId, At, At, String);
    write CallbacksQueued = "queries/callbacks_queued.sql": (&'a [RowId]) -> ();
    write InsertNotice = "queries/insert_notice.sql":
        (RowId, &'a str, &'a str, At, At) -> ();
    write ChangeNotice = "queries/change_notice.sql":
        (RowId, &'a str, &'a str, At, At) -> ();
    write PutNoticeText = "queries/put_notice_text.sql":
        (RowId, &'a str, &'a str) -> ();
    write CloseNotice = "queries/end_notice.sql":
        (RowId,) -> (String,);
    read OpenNotices = "queries/open_notices.sql":
        (&'a str,) -> (RowId, String, String, String, At, At);
    write Watch = "queries/watch.sql":
        (RowId, RowId) -> ();
    read Watching = "queries/watching.sql":
        (RowId, RowId) -> (RowId,);
    read UntoldWatchers = "queries/untold_watchers.sql":
        () -> (RowId, RowId);
    write WatcherTold = "queries/watcher_told.sql":
        (RowId, RowId) -> ();
    read OverdueNotices = "queries/overdue_notices.sql":
        () -> (RowId,);
    write NoticesAlerted = "queries/notices_alerted.sql":
        (&'a [RowId],) -> ();
    read OwnWork = "queries/own_work.sql":
        (RowId, &'a str) -> (String,);
    write Mark = "queries/mark.sql":
        (RowId, i32, &'a str, &'a str) -> ();
    read Measures = "queries/measures.sql":
        (&'a str, &'a str) -> (i64, i64, i64);
}

/// id, owner, party, state, channel, language, team, assignee, context, created, etag,
/// ticket, whether a solved one can still be reopened.
pub(crate) type ConversationRow = (
    RowId,
    String,
    RowId,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    At,
    i64,
    Option<String>,
    bool,
);

/// id, seq, author, body, created, and of the file: id, kind, media, size, scan.
pub(crate) type MessageRow = (
    RowId,
    i32,
    String,
    Option<Vec<u8>>,
    At,
    Option<RowId>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
);

/// id, scan, kind, media, size, hash.
pub(crate) type UploadRow = (
    RowId,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<Vec<u8>>,
);

/// id, conversation, kind, media, hash.
pub(crate) type ScanRow = (RowId, RowId, String, String, Vec<u8>);

/// party, team, ticket, message id, author, body, file id, media, scan, state.
pub(crate) type DeskRow = (
    RowId,
    String,
    Option<String>,
    Option<RowId>,
    Option<String>,
    Option<Vec<u8>>,
    Option<RowId>,
    Option<String>,
    Option<String>,
    String,
);
