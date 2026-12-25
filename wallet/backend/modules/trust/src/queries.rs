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
    read LiftBegun = "queries/lift_begun.sql": (&'a str, &'a str, RowId) -> (bool);
    write NoteLiftBegun = "queries/note_lift_begun.sql": (&'a str, &'a str, RowId) -> ();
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

/// The columns of `queries/relation.sql`.
pub(crate) type RelationRow = (
    RowId,
    RowId,
    RowId,
    i64,
    String,
    Vec<String>,
    String,
    Option<At>,
    bool,
    bool,
    bool,
);

/// Relation, person and trusted person.
pub(crate) type Ids = (RowId, RowId, RowId);

kit_db::queries! {
    module = "trust", list = PROTECTIONS;
    write EnsureChoice = "queries/ensure_choice.sql": (RowId) -> ();
    write EnsureChoices = "queries/ensure_choices.sql": (&'a [RowId]) -> ();
    read ChoiceRow = "queries/choice_row.sql": (RowId) ->
        (String, i64, Option<String>, Option<i64>, Option<At>, i64, i64);
    write SetChoice = "queries/set_choice.sql": (RowId, &'a str, i64) -> ();
    write LoosenChoice = "queries/loosen_choice.sql": (RowId, &'a str, i64, i64, i64) -> (At);
    write NoteProof = "queries/note_proof.sql":
        (RowId, &'a str, RowId, &'a str, &'a str, Option<RowId>, RowId) -> (i64);
    read LatestProofs = "queries/latest_proofs.sql": (RowId) ->
        (RowId, String, String, Option<RowId>, RowId);
    write BumpSend = "queries/bump_send.sql": (&'a [RowId]) -> ();
    write MarkSent = "queries/mark_sent.sql": (RowId, i64) -> ();
    write PostponeSend = "queries/postpone_send.sql": (RowId) -> ();
    read Unsent = "queries/unsent.sql": (i64) -> (RowId);
    read Relations = "queries/relations.sql": (RowId) ->
        (RowId, RowId, RowId, i64, String, Vec<String>, String, Option<At>, bool, bool, bool);
    read Relation = "queries/relation.sql": (RowId) ->
        (RowId, RowId, RowId, i64, String, Vec<String>, String, Option<At>, bool, bool, bool);
    write LockServing = "queries/lock_serving.sql": (RowId) -> (i64);
    read Serving = "queries/serving.sql": (RowId) -> (i64);
    write InsertRelation = "queries/insert_relation.sql":
        (RowId, RowId, i64, &'a str, &'a [String]) -> (RowId);
    write TightenRelation = "queries/tighten_relation.sql": (RowId, i64, &'a [String]) -> ();
    write LeaveRelation = "queries/leave_relation.sql":
        (RowId, i64, Option<i64>, Option<&'a [String]>) -> (At);
    write StayRelation = "queries/stay_relation.sql": (RowId) -> ();
    write EndRelation = "queries/end_relation.sql": (RowId, &'a str, &'a str) -> ();
    write AcceptRelation = "queries/accept_relation.sql": (RowId, i16) -> ();
    write ReleaseCovered = "queries/release_covered.sql": (RowId, &'a str, i64, &'a [String]) -> ();
    write StartRelease = "queries/start_release.sql": (RowId, i64) -> ();
    write StopRelease = "queries/stop_release.sql": (RowId) -> ();
    take DueChoices = "queries/due_choices.sql": (i64) -> (RowId, At);
    take DueLeaving = "queries/due_leaving.sql": (i64) -> (RowId, RowId, RowId);
    write FollowRelations = "queries/follow_relations.sql": (&'a [RowId]) -> (RowId, RowId, RowId);
    take DueReleases = "queries/due_releases.sql": (i64) -> (RowId, RowId, RowId);
    take DueInvitations = "queries/due_invitations.sql": (i64) -> (RowId, RowId, RowId);
    write ExpireOwn = "queries/expire_own.sql": (RowId) -> (RowId, RowId, RowId);
    read PaymentWait = "queries/payment_wait.sql": (RowId) ->
        (RowId, Vec<u8>, At, bool, Option<RowId>, Option<RowId>, Option<RowId>, Option<RowId>,
        Option<Vec<u8>>);
    write BeginWait = "queries/begin_wait.sql": (RowId, RowId, &'a [u8], i64, &'a [u8]) -> (At);
    read DeclinedLately = "queries/declined_lately.sql": (RowId, &'a [u8]) -> (bool);
    write DeclineWait = "queries/decline_wait.sql": (RowId, RowId, Option<&'a [u8]>) -> ();
    read UnreadNotices = "queries/unread_notices.sql": (RowId) -> (RowId, String, String, String);
    write NoteRead = "queries/note_read.sql": (RowId, RowId) -> ();
    write ConfirmWait = "queries/confirm_wait.sql": (RowId, RowId, RowId, RowId) -> ();
    read Now = "queries/now.sql": () -> (At);
}

kit_db::queries! {
    module = "trust", list = WARNINGS;
    write ShowWarnings = "queries/show_warnings.sql":
        (RowId, RowId, At, &'a [String], &'a [i64]) -> ();
    read WarningRow = "queries/warning_row.sql": (RowId, &'a str) ->
        (RowId, Option<String>, bool, bool, bool, bool);
    write LeaveWarning = "queries/leave_warning.sql": (RowId, &'a str) -> ();
    write AnswerRow = "queries/answer_warning.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str, &'a str, &'a [u8]) -> ();
    write ResendAnswer = "queries/resend_answer.sql": (RowId, &'a str, &'a [u8]) -> ();
    write RecordedAnswer = "queries/record_answer.sql": (RowId, &'a str) -> ();
    read AnswersOf = "queries/answers_of.sql": (RowId) -> (RowId, String, Option<String>, At);
    read ReportedMovements = "queries/reported_movements.sql": (Option<&'a str>) -> (RowId);
    read WarningEffects = "queries/warning_effects.sql":
        (Option<&'a str>, Option<&'a str>, &'a [RowId]) ->
        (String, String, i64, i64, i64, i64, i64);
    read WarnedToday = "queries/warned_today.sql": () -> (i64, bool);
    write NoteTold = "queries/note_told.sql": () -> ();
}

kit_db::queries! {
    module = "trust", list = NOTICES;
    write LockNotices = "queries/lock_notices.sql": () -> (i64);
    read OpenNotices = "queries/open_notices.sql": () -> (i64, At);
    write InsertNotice = "queries/insert_notice.sql":
        (&'a [String], At, At, RowId, RowId, i16) -> (RowId);
    write InsertTexts = "queries/insert_texts.sql":
        (RowId, &'a [String], &'a [String], &'a [String]) -> ();
    write EndNotice = "queries/end_notice.sql": (RowId, RowId) -> ();
    read NoticesFor = "queries/notices_for.sql": (&'a [String]) -> (RowId, String, String, String);
}

/// The columns of `queries/report_rows.sql`.
pub(crate) type ReportRow = (
    RowId,
    i64,
    RowId,
    String,
    String,
    Option<String>,
    i32,
    Option<RowId>,
    At,
    At,
    bool,
);

kit_db::queries! {
    module = "trust", list = REPORTS;
    read ReportByRequest = "queries/report_by_request.sql": (&'a str) -> (RowId);
    write InsertReport = "queries/insert_report.sql":
        (&'a str, RowId, RowId, &'a str, bool, &'a str, i64) -> (RowId);
    write InsertPayments = "queries/insert_payments.sql": (RowId, RowId, &'a str) -> ();
    write LockReceiver = "queries/lock_receiver.sql": (&'a str) -> (i64);
    write RecordNoteRead = "queries/record_note_read.sql": (RowId, &'a str, RowId, &'a [u8]) -> ();
    write InsertFact = "queries/insert_fact.sql": (RowId, &'a str, &'a [u8]) -> (RowId);
    write InsertReportSteps = "queries/insert_report_steps.sql": (RowId, &'a str) -> ();
    write JoinReports = "queries/join_reports.sql": (RowId) -> ();
    read JoinedReports = "queries/joined_reports.sql": (&'a [RowId]) -> (RowId, RowId);
    lock(20) LockReports = "queries/lock_reports.sql": (&'a [RowId]) -> (RowId);
    write ClaimReportSteps = "queries/claim_report_steps.sql": (RowId) -> (RowId, i32, String, RowId);
    take ClaimReportDue = "queries/claim_report_due.sql": (i64) -> (RowId, i32, String, RowId);
    write StepResult = "queries/step_result.sql":
        (RowId, i32, &'a str, RowId, &'a str, Option<&'a str>, Option<&'a str>) -> ();
    write KeepCase = "queries/keep_case.sql": (RowId, i32, RowId) -> ();
    read ReportRows = "queries/report_rows.sql": (&'a [RowId]) ->
        (RowId, i64, RowId, String, String, Option<String>, i32, Option<RowId>, At, At, bool);
    read ReportPayments = "queries/report_payments.sql": (&'a [RowId]) ->
        (RowId, RowId, Option<RowId>, i64, String);
    read ReportSteps = "queries/report_steps.sql": (&'a [RowId]) ->
        (RowId, i32, String, RowId, String, Option<String>, Option<String>, At);
    read ReportFacts = "queries/report_facts.sql": (&'a [RowId]) -> (RowId, RowId, String, Vec<u8>);
    read ReportCases = "queries/report_cases.sql": (&'a [RowId]) -> (RowId, RowId);
    read PartyReports = "queries/party_reports.sql": (RowId, i64) -> (RowId);
    write ReopenReport = "queries/reopen_report.sql": (RowId, i64) -> ();
    read OthersReport = "queries/others_report.sql": (RowId) -> (bool);
    write Withdraw = "queries/withdraw_report.sql": (RowId, &'a str) -> ();
    read WithdrawnBy = "queries/withdrawn_by.sql": (RowId) -> (Option<String>);
    write FreePayments = "queries/free_payments.sql": (RowId) -> ();
    write EndPending = "queries/end_pending.sql": (RowId) -> ();
    write AskKeep = "queries/ask_keep.sql":
        (RowId, &'a [RowId], RowId, &'a str, &'a str, Option<RowId>, RowId, i32, i32, i32) ->
        (RowId);
    write RecordKept = "queries/record_kept.sql":
        (RowId, RowId, i64, &'a str, RowId, At) -> (RowId);
    write ReleaseKept = "queries/release_kept.sql": (RowId, RowId) ->
        (RowId, Option<i64>, Option<String>, Option<At>);
    read ReportKept = "queries/report_kept.sql": (&'a [RowId]) ->
        (RowId, RowId, String, RowId, String, String, Option<RowId>, RowId, RowId);
    write RearmRelease = "queries/rearm_release.sql": (RowId, RowId) -> ();
    write ReleaseHeld = "queries/release_held.sql": (RowId) -> ();
    take ReleaseOver = "queries/release_over.sql": (i64) -> (RowId, RowId);
    read OwnObligations = "queries/own_obligations.sql": (RowId) -> (RowId);
    read KeptFrom = "queries/kept_from.sql": (RowId) -> (bool);
    write CloseRelations = "queries/close_relations.sql": (RowId) -> (RowId, RowId, RowId);
    write ArmKeeps = "queries/arm_keeps.sql": (RowId, &'a [RowId]) -> ();
    write EndKeepStep = "queries/end_keep_step.sql": (RowId, RowId) -> ();
    write ArmReleases = "queries/arm_releases.sql": (&'a [RowId], &'a [RowId]) -> ();
    write EndKeeping = "queries/end_keeping.sql": (RowId, &'a str) -> ();
    write DecideReport = "queries/decide_report.sql": (RowId, RowId, &'a str) -> ();
    write NoteDecision = "queries/note_decision.sql": (RowId) -> ();
    take ClaimClosing = "queries/claim_closing.sql": (i64) -> (RowId);
    write CloseReport = "queries/close_report.sql": (RowId) -> ();
}
