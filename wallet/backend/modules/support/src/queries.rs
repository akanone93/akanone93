// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "support", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, i32, &'a [u8]) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, i32, &'a [u8], &'a [u8], Option<RowId>) -> ();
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
    write GuessesBlocked = "queries/guesses_blocked.sql": (&'a str) -> (Option<bool>,);
    write LookAtBlock = "queries/look_at_block.sql": (&'a str, &'a str, &'a str) -> ();
    write RecordAbility = "queries/record_ability.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, RowId, RowId, &'a [u8]) -> ();
    write ClaimComplaint = "queries/claim_complaint.sql": (RowId, &'a str) -> ();
    write AskComplaint = "queries/ask_complaint.sql": (RowId, &'a str) -> ();
    write NameConcerned = "queries/name_concerned.sql": (RowId, &'a str, &'a str) -> ();
    read DisputeEvidence = "queries/dispute_evidence.sql": (RowId) -> (String, String, At, String);
    read ReleasedFile = "queries/released_file.sql": (RowId) ->
        (RowId, String, Option<String>, i64);
    read ReleasedPart = "queries/released_part.sql": (RowId, i32) -> (RowId, Vec<u8>);
    write AskSatisfaction = "queries/ask_satisfaction.sql": (RowId, &'a str) -> ();
    write AnswerSatisfaction = "queries/answer_satisfaction.sql": (RowId, &'a str, i32) -> ();
    read SearchMisses = "queries/search_misses.sql": () -> (String, String, i64);
    read ArticleShares = "queries/article_shares.sql": () -> (String, i32, i64, i64);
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
        () -> (RowId, RowId, String);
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
    write OpenCase = "queries/open_complaint.sql":
        (RowId, &'a str, &'a str, RowId, &'a str, &'a str, &'a str, Option<RowId>, &'a [u8],
         Option<RowId>, At, At, &'a str, i32, &'a str, i64) -> (String, Option<String>);
    write SetAbout = "queries/set_about.sql": (RowId, Option<&'a str>, Option<&'a str>) -> ();
    read ComplaintOf = "queries/complaint.sql": (RowId) ->
        (RowId, String, String, RowId, String, String, Option<RowId>, String, i32, At, At, String,
         Option<String>, bool, Option<String>, Option<String>);
    lock(11) LockComplaint = "queries/lock_complaint.sql": (&'a [RowId]) -> (RowId);
    read CaseStatements = "queries/case_statements.sql": (RowId) -> (RowId, Vec<u8>, At);
    write AddStatement = "queries/add_statement.sql":
        (RowId, RowId, &'a str, &'a str, &'a [u8], Option<&'a str>, At) -> ();
    write QueueCase = "queries/queue_case.sql":
        (&'a [RowId], &'a str, &'a str, &'a str, Option<RowId>) -> ();
    write ClaimCase = "queries/claim_case.sql": (RowId, &'a str) -> ();
    write AssignCase = "queries/assign_case.sql": (RowId, &'a str) -> ();
    write AddStep = "queries/add_step.sql": (RowId, &'a str, &'a str, Option<&'a str>) -> ();
    write AnswerCase = "queries/answer_case.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str, i64) -> ();
    read AnsweredBefore = "queries/answered_before.sql": (RowId, &'a str) -> (bool);
    write EscalateCase = "queries/escalate_case.sql": (RowId, &'a str, &'a str) -> ();
    write SetRootCause = "queries/set_root_cause.sql": (RowId, &'a str) -> ();
    write WithdrawCase = "queries/withdraw_case.sql": (RowId, &'a str) -> ();
    write ReplyCase = "queries/reply_case.sql": (RowId, &'a str) -> ();
    read ListCaseRows = "queries/list_cases.sql":
        (Option<&'a str>, Option<i32>, Option<&'a str>, Option<At>, Option<RowId>) ->
        (RowId, String, String, i32, At, Option<String>, RowId, Option<String>, Option<String>,
         Option<String>, String, Option<RowId>);
    read WatchCases = "queries/watch_cases.sql": () -> (RowId, String);
    write MarkClaim = "queries/mark_claim.sql": (&'a [RowId]) -> ();
    write MarkTried = "queries/mark_tried.sql": (&'a [i64], &'a [i64], &'a [RowId]) -> ();
    write MarkLate = "queries/mark_late.sql": (&'a [RowId]) -> ();
    write MarkOverdue = "queries/mark_overdue.sql": (&'a [RowId]) -> ();
    take PassTime = "queries/pass_time.sql": () -> (RowId, RowId);
    take DelayNotices = "queries/delay_notices.sql": (i64) -> (RowId, RowId, String, At, String);
    write EndWaiting = "queries/end_waiting.sql": (i64) -> ();
    write CloseAnswered = "queries/close_answered.sql": () -> ();
    read WaitingCases = "queries/waiting_cases.sql": () ->
        (i64, String, RowId, String, RowId, Option<String>, String, String, At, Option<String>,
         Option<String>, Option<Vec<u8>>, Option<String>, Option<RowId>);
    write CaseDelivered = "queries/case_delivered.sql": (i64, Option<&'a str>) -> ();
    read GroupOpen = "queries/group_open.sql": (&'a str) -> (bool);
    write ReopenCase = "queries/reopen_case.sql": (RowId, At, &'a str) -> ();
    read OpenSame = "queries/open_same.sql": (RowId) -> (String);
    read ListOwnCaseRows = "queries/list_own_cases.sql": (&'a str, bool, RowId) ->
        (RowId, String, String, i32, At, bool, Option<String>, String);
    write AskCompensation = "queries/ask_compensation.sql": (RowId, i64, &'a str, &'a str, i64) ->
        (String, Option<String>, Option<RowId>);
    write RefuseCompensation = "queries/refuse_compensation.sql": (RowId) -> ();
    write ApproveCompensation = "queries/approve_compensation.sql": (RowId, &'a str, RowId) -> ();
    write LinkCompensation = "queries/link_compensation.sql": (RowId, RowId) -> ();
    read Report = "queries/report.sql": (At, At) ->
        (String, Option<String>, Option<String>, i64, i64, i64, i64);
    write DeleteComplaint = "queries/delete_complaint.sql": (RowId) -> (bool);
    read ExpiredCases = "queries/expired_cases.sql": (At, Option<RowId>, i64) -> (RowId, RowId, At);
    read CaseParty = "queries/case_party.sql": (RowId) -> (RowId);
    read OpenCases = "queries/open_cases.sql": (RowId) -> (RowId, Option<RowId>);
    write EnterWaiting = "queries/enter_waiting.sql": (&'a str) -> ();
    write SolveAll = "queries/solve_all.sql": (&'a str) -> ();
    write CloseAll = "queries/close_all.sql": (&'a str) -> (RowId);
    write StopNotices = "queries/stop_notices.sql": (RowId) -> ();
    lock(12) LockDispute = "queries/lock_dispute.sql": (&'a [RowId]) -> (RowId);
    read DisputeOf = "queries/dispute.sql": (RowId) -> (String);
    write OpenDisputeRow = "queries/open_dispute.sql":
        (&'a str, i64) -> (String, Option<String>);
    write AddDisputeStatement = "queries/add_dispute_statement.sql":
        (RowId, RowId, &'a str, &'a str, &'a [u8], At) -> ();
    read DisputeStatements = "queries/dispute_statements.sql":
        (RowId) -> (RowId, String, Vec<u8>, At);
    write QueueDispute = "queries/queue_dispute.sql": (RowId, &'a str, &'a str, &'a str) -> ();
    write WithdrawDisputeRow = "queries/withdraw_dispute.sql": (RowId, &'a str) -> ();
    read Collecting = "queries/collecting.sql": () -> (String);
    write AddEvidence = "queries/add_evidence.sql": (RowId, &'a str) -> ();
    write EndCollecting = "queries/end_collecting.sql": (RowId, &'a str) -> ();
    read DisputeOutboxDue = "queries/dispute_outbox_due.sql":
        () -> (i64, String, String, String, i32, String);
    write DisputeDelivered = "queries/dispute_delivered.sql": (i64) -> ();
    write StepFailed = "queries/step_failed.sql": (i64) -> ();
    write TakeBack = "queries/take_back.sql": () -> ();
    read MoneyOpen = "queries/money_open.sql":
        () -> (String, i32, i64, Option<String>, Option<RowId>, bool, String);
    write MoneyTold = "queries/money_told.sql": (RowId, &'a str, i32) -> ();
    write MoneyDone = "queries/money_done.sql":
        (RowId, &'a str, i32, RowId, Option<&'a str>, bool) -> ();
    write MoneyRefused = "queries/money_refused.sql": (RowId, &'a str, i32) -> ();
    write ConfirmMoney = "queries/confirm_money.sql": (RowId) -> ();
    read MoneyOf = "queries/money_of.sql":
        (RowId) -> (String, String, i64, Option<String>, Option<RowId>);
    write AskMoney = "queries/ask_money.sql":
        (RowId, &'a str, i32, i64, Option<&'a str>) -> ();
    read CreditsDue = "queries/credits_due.sql": () -> (String);
    write MarkCredit = "queries/mark_credit.sql": (RowId, bool) -> ();
    write MarkProvisionalLate = "queries/mark_provisional_late.sql": () -> ();
    write Silence = "queries/silence.sql": () -> ();
    write OtherAnswered = "queries/other_answered.sql": (RowId, bool, &'a str) -> ();
    write Appeal = "queries/appeal.sql": (RowId, &'a str, &'a str) -> ();
    write TakeAppeal = "queries/take_appeal.sql": (RowId) -> ();
    read DecidedBefore = "queries/decided_before.sql": (RowId, &'a str, &'a str) -> (bool);
    write Decide = "queries/decide.sql":
        (RowId, &'a str, i64, &'a str, &'a str, Option<&'a str>, Option<i64>, i64, At) -> ();
    write RaiseExecution = "queries/raise_execution.sql": () -> ();
    write TokenDelivered = "queries/token_delivered.sql": (RowId) -> ();
    write CardChanged = "queries/card_changed.sql": (&'a str, &'a str) -> ();
    read Overdue = "queries/overdue.sql": () -> (String);
    write MarkOverdueDispute = "queries/mark_overdue_dispute.sql": (RowId, At) -> ();
    read OpenDisputes = "queries/open_disputes.sql": (RowId) -> (RowId, RowId);
    read DisputeParty = "queries/dispute_party.sql": (RowId) -> (RowId);
    write DeleteDispute = "queries/delete_dispute.sql": (RowId) -> (bool);
    read ExpiredDisputes = "queries/expired_disputes.sql":
        (At, Option<RowId>, i64) -> (RowId, RowId, At);
    write CloseDisputes = "queries/close_disputes.sql": () -> ();
    write JoinDeception = "queries/join_deception.sql": (RowId, &'a str, &'a str) -> (bool);
    write InDeception = "queries/in_deception.sql": (RowId) -> (bool);
    read DeceivedPayments = "queries/deceived_payments.sql": (RowId) -> (RowId);
    write SetFailing = "queries/set_failing.sql": (RowId, Option<bool>) -> ();
    read DeceptionOf = "queries/deception_of.sql": (RowId) -> (bool, bool, Option<i64>, i64,
        i32, Vec<String>, Option<i32>, Option<bool>, i64, i64, i64, bool);
    write WarnDeceptions = "queries/warn_deceptions.sql": () -> ();
    read DeceptionDues = "queries/deception_dues.sql":
        () -> (i64, String, RowId, i32, i64, bool, String);
    write DueTried = "queries/due_tried.sql": (&'a [i64]) -> ();
    write DueTold = "queries/due_told.sql": (i64) -> ();
    write DueDone = "queries/due_done.sql": (i64) -> ();
    write NoteReturn = "queries/note_return.sql": (&'a str, RowId, i64, &'a str) -> (String);
    write NewClaim = "queries/register_claim.sql": (RowId, &'a str, &'a str, &'a str, RowId,
        RowId, &'a str, i64, i64, i32, &'a str, At, At) -> ();
    read ClaimOf = "queries/incoming_claim.sql": (RowId) -> (String, String, String, RowId,
        RowId, String, i64, i64, i32, At, Option<i64>, Option<String>);
    write SettleClaim = "queries/decide_claim.sql":
        (RowId, i64, &'a str, &'a [u8], &'a str, &'a str) -> ();
    read DeceptionsLate = "queries/deceptions_late.sql": (bool) -> (i64, i64);
    read ClaimsWatched = "queries/claims_watched.sql": () -> (RowId, RowId, RowId, At, i16);
    write ClaimWarned = "queries/claim_warned.sql": (RowId, i16) -> ();
    read ClaimsUnpaid = "queries/claims_unpaid.sql":
        () -> (RowId, RowId, String, i64, String, String);
    write ClaimsTried = "queries/claims_tried.sql": (&'a [RowId]) -> ();
    write ClaimPaid = "queries/claim_paid.sql": (RowId, RowId, bool) -> ();
    write OpenReceiverClaim = "queries/open_receiver_claim.sql":
        (RowId, RowId, Option<RowId>, &'a str, i64) -> ();
    read ReceiverClaimOf = "queries/receiver_claim.sql": (RowId) -> (RowId, Option<RowId>, String,
        i64, At, Option<String>, Option<RowId>);
    write EndReceiverClaim = "queries/close_receiver_claim.sql":
        (RowId, &'a str, Option<RowId>, &'a [u8], &'a str, &'a str) -> ();
    read ReceiverClaimsWatched = "queries/receiver_claims_watched.sql":
        () -> (RowId, Option<RowId>, bool);
    write ReceiverClaimQueued = "queries/receiver_claim_queued.sql": (RowId, i16) -> ();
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

/// id, number, owner, party, source, category, movement, state, level, received, due, unit,
/// outcome, assigned, staff complained about, team complained about.
pub(crate) type ComplaintRow = (
    RowId,
    String,
    String,
    RowId,
    String,
    String,
    Option<RowId>,
    String,
    i32,
    At,
    At,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
);

/// entry, kind, case, number, party, group item, priority, reason, due, outcome, reason of the
/// answer, sealed words, authority, statement.
pub(crate) type WaitingCaseRow = (
    i64,
    String,
    RowId,
    String,
    RowId,
    Option<String>,
    String,
    String,
    At,
    Option<String>,
    Option<String>,
    Option<Vec<u8>>,
    Option<String>,
    Option<RowId>,
);

/// One entry that still has to leave: ID, kind, word, priority, attempts and the dispute.
pub(crate) type DisputeOutboxRow = (i64, String, String, String, i32, String);
/// One act that is open: act, round, amount, who asked, the credit movement, told, dispute.
pub(crate) type MoneyOpenRow = (
    String,
    i32,
    i64,
    Option<String>,
    Option<RowId>,
    bool,
    String,
);
