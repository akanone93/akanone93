// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

/// ID, list, subject kind, subject, exempts, amount, currency, state, reason, note, owner,
/// confirmed by, start, end, and whether the time to confirm runs.
pub(crate) type EntryRow = (
    RowId,
    String,
    String,
    String,
    Vec<String>,
    Option<i64>,
    Option<String>,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    At,
    At,
    bool,
);

kit_db::queries! {
    module = "risk", list = ALL;
    read RuleQuality = "queries/rule_quality.sql": (&'a [String], i32) -> (String, i64, i64, i64, i64, i64, i64, bool);
    write AddFraudDeadline = "queries/add_fraud_deadline.sql": (RowId, i64) -> ();
    write AddFraudReport = "queries/add_fraud_report.sql": (RowId, &'a str) -> ();
    read FraudDue = "queries/fraud_due.sql": (i64) -> (RowId, String);
    read RecheckDay = "queries/recheck_day.sql": (&'a str, &'a [u8], i64) -> (RowId, String, String, String, String, Vec<String>, Option<i64>, Option<String>, i64);
    write AddReport = "queries/add_report.sql": (RowId, &'a str) -> ();
    read OpenReports = "queries/open_reports.sql": (i64) -> (RowId, String);
    write ReportAccepted = "queries/report_accepted.sql": (RowId) -> ();
    read DueNotices = "queries/due_notices.sql": (i64) -> (RowId, String);
    write AddNotice = "queries/add_notice.sql": (RowId) -> ();
    write OncePerDay = "queries/once_per_day.sql": (&'a str, i32) -> (bool);
    read CheckSignals = "queries/check_signals.sql": (i32, i32) -> (i64);
    read NewestRelease = "queries/newest_release.sql": () -> (i64, String, String, String, String, Vec<u8>, String, Vec<u8>, String, String);
    write AddRelease = "queries/add_release.sql": (i64, &'a str, &'a str, &'a str, &'a str, &'a str, &'a [u8], &'a str, &'a [u8], &'a str, &'a str) -> ();
    read ReleaseReady = "queries/release_ready.sql": (&'a str) -> (bool, bool);
    write EndRuns = "queries/end_runs.sql": (&'a str) -> ();
    read RunningRuns = "queries/running_runs.sql": (i64) -> (RowId, String, String);
    read TrialOf = "queries/trial_of.sql": (&'a str) -> (String);
    write AddTrial = "queries/add_trial.sql": (&'a str, &'a str) -> ();
    read History = "queries/history.sql": () -> (bool);
    read TrialActs = "queries/trial_acts.sql": (RowId, i64) -> (RowId, String, bool);
    write StartRun = "queries/start_run.sql": (RowId, &'a str, &'a str, &'a str, i64) -> ();
    read RunOf = "queries/run_of.sql": (RowId) -> (String, String, At, bool);
    write EndRun = "queries/end_run.sql": (RowId) -> ();
    read DueResults = "queries/due_results.sql": (i64) -> (RowId, String);
    read SilentHits = "queries/silent_hits.sql": (RowId, i64) -> (String, i64);
    write MarkDelivered = "queries/delivered.sql": (RowId) -> ();
    read Surge = "queries/surge.sql": (i32) -> (Option<Vec<String>>);
    read Standing = "queries/standing.sql": (&'a [String], &'a str, &'a str, bool, i32) -> (String, Option<String>, bool, bool);
    read Lists = "queries/lists.sql": (i32) -> (String, String, bool);
    write SetList = "queries/set_list.sql": (&'a str, &'a str, At) -> ();
    read ListOf = "queries/list_of.sql": (&'a str) -> (String, At);
    write AddRescreen = "queries/add_rescreen.sql": (&'a str, &'a str) -> ();
    read OpenRescreen = "queries/open_rescreen.sql": () -> (String, String, String);
    read LateRescreen = "queries/late_rescreen.sql": (i64) -> (bool);
    write AdvanceRescreen = "queries/advance_rescreen.sql": (&'a str, &'a str, &'a str, bool) -> ();
    write AddDue = "queries/add_due.sql": (&'a str, &'a str) -> ();
    read DueParties = "queries/due_parties.sql": (i64) -> (String, String);
    write DueDone = "queries/due_done.sql": (&'a str) -> ();
    write AddScreening = "queries/add_screening.sql": (RowId, &'a str, &'a str, Option<&'a str>, &'a str, &'a [String], &'a str) -> ();
    lock(50) FindScreening = "queries/find_screening.sql": (&'a [RowId]) -> (String, Option<String>, String);
    write SetScreening = "queries/set_screening.sql": (RowId, &'a str, &'a [String], &'a str) -> ();
    write ScreeningState = "queries/screening_state.sql": (RowId, &'a str) -> ();
    read ScreeningHits = "queries/screening_hits.sql": (RowId) -> (String, Option<String>, String);
    read MovementOpen = "queries/movement_open.sql": (&'a str) -> (bool);
    read HeldOnlyScreening = "queries/held_only_screening.sql": (&'a str) -> (bool);
    read Cleared = "queries/cleared.sql": (&'a str, &'a [String], &'a [String], &'a [String], &'a str) -> (i64);
    write AddClearance = "queries/add_clearance.sql": (&'a str, &'a [String], &'a [String], &'a [String], &'a str, &'a str, &'a str, i64) -> ();
    write OpenCaseRow = "queries/open_case.sql": (RowId, &'a str, &'a str, Option<&'a str>, i64, Option<i64>, &'a [String]) -> ();
    read CaseOf = "queries/case_of.sql": (&'a str, &'a str) -> (RowId, At);
    lock(40) LockCaseOf = "queries/lock_case_of.sql": (&'a [RowId]) -> (RowId);
    lock(40) LockCase = "queries/lock_case.sql": (&'a [RowId]) -> (String, String, Option<String>, String, Option<String>, Option<String>, Option<String>, i32, At, Option<String>, bool, Option<String>, Vec<String>);
    read CaseMore = "queries/case_more.sql": (RowId) -> (Vec<String>, Option<i64>, Option<i64>, Option<String>, bool);
    write SetCase = "queries/set_case.sql": (RowId, &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a [String], Option<&'a str>, bool, &'a [String], Option<i64>) -> ();
    write CloseScreeningCase = "queries/close_screening_case.sql": (&'a str) -> ();
    write Prohibit = "queries/prohibit.sql": (&'a str, i32) -> ();
    read Conflict = "queries/conflict.sql": (&'a [String], &'a [String]) -> (bool, bool);
    read ScreeningSeen = "queries/screening_seen.sql": (RowId) -> (String, Option<String>, String);
    read ScreeningMoved = "queries/screening_moved.sql": (RowId, &'a str) -> (bool);
    read Released = "queries/released.sql": (&'a str, Option<i64>, Option<&'a str>) -> (Vec<String>);
    write DecideSystem = "queries/decide_system.sql": (RowId, &'a str, &'a str) -> ();
    read Unrestricted = "queries/unrestricted.sql": (i64) -> (String);
    write Restricted = "queries/restricted.sql": (&'a str) -> ();
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    write StartKey = "queries/start_key.sql": (&'a str, &'a str, RowId, &'a str) -> (bool);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str) -> ();
    write LockSubjects = "queries/lock_subjects.sql": (&'a [String]) -> (i32);
    write AddDecision = "queries/add_decision.sql": (RowId, &'a str, &'a str, Option<&'a str>, &'a str, &'a str, &'a str, &'a str, &'a [String], &'a [String], Option<i64>, Option<&'a str>, Option<&'a str>, &'a [String], bool) -> ();
    read FindDecision = "queries/find_decision.sql": (RowId) -> (String);
    read Protections = "queries/protections.sql": (&'a [String]) -> (String, bool, Option<String>, Option<i64>, Vec<String>, String, i64);
    write SetProtectionRow = "queries/set_protection.sql": (&'a str, bool, Option<&'a str>, Option<i64>, &'a [String], &'a str, i64) -> ();
    write UseEvidence = "queries/use_evidence.sql": (&'a str) -> ();
    write AddWarningAnswer = "queries/add_warning_answer.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    read WarningAnswers = "queries/warning_answers.sql": (&'a str, &'a str) -> (String, String);
    write AddEntry = "queries/add_entry.sql": (&'a str, &'a str, &'a str, Option<At>, i64, &'a str) -> (String);
    read Counted = "queries/counted.sql": (&'a str, &'a str, &'a str) -> (bool);
    write TakeOut = "queries/take_out.sql": (&'a str) -> (i64);
    write Fold = "queries/fold.sql": (At, i32, i32) -> (i64);
    read SignalValues = "queries/signal_values.sql": (&'a [String], &'a [String], &'a [i64], &'a [String], Option<At>, i32, i32) -> (i32, i64);
    read Marks = "queries/marks.sql": (&'a str, &'a [String]) -> (String, At, String);
    write SetMark = "queries/set_mark.sql": (&'a str, &'a str, At, &'a str, bool) -> (i32);
    write JoinParty = "queries/join_party.sql": (&'a str, &'a str) -> (i64);
    write SetFeed = "queries/set_feed.sql": (At) -> ();
    read Feed = "queries/feed.sql": () -> (At, At);
    read EntriesInEffect = "queries/entries_in_effect.sql": (&'a [String], &'a [String]) -> (RowId, String, String, Vec<String>, Option<i64>, Option<String>);
    write ReportAccount = "queries/report_account.sql": (RowId, &'a str, &'a [u8], &'a str, i32) -> ();
    take NextReports = "queries/next_reports.sql": (i64) -> (RowId, String, String, Option<Vec<u8>>, String, bool);
    write AccountEntered = "queries/account_entered.sql": (RowId, &'a str) -> ();
    write AccountWithdrawn = "queries/account_withdrawn.sql": (RowId) -> ();
    write WithdrawalTold = "queries/withdrawal_told.sql": (RowId) -> ();
    take ForgetNumbers = "queries/forget_numbers.sql": (i64) -> (RowId);
    write AddListEntry = "queries/add_list_entry.sql": (RowId, &'a str, &'a str, &'a str, &'a [String], Option<i64>, Option<&'a str>, &'a str, &'a str, Option<&'a str>, &'a str, i64, Option<At>, At) -> ();
    read FindListEntry = "queries/find_list_entry.sql": (RowId) -> (RowId, String, String, String, Vec<String>, Option<i64>, Option<String>, String, String, Option<String>, String, Option<String>, At, At, bool);
    lock(20) LockListEntry = "queries/lock_list_entry.sql": (&'a [RowId]) -> (RowId, String, String, String, Vec<String>, Option<i64>, Option<String>, String, String, Option<String>, String, Option<String>, At, At, bool);
    write SetListState = "queries/set_list_state.sql": (RowId, &'a str, Option<&'a str>) -> ();
    read EntriesBySubject = "queries/entries_by_subject.sql": (&'a str, Option<RowId>, Option<&'a str>, i64) -> (RowId, String, String, String, Vec<String>, Option<i64>, Option<String>, String, String, Option<String>, String, Option<String>, At, At, bool);
    read EntriesByOwner = "queries/entries_by_owner.sql": (&'a str, Option<RowId>, Option<&'a str>, i64) -> (RowId, String, String, String, Vec<String>, Option<i64>, Option<String>, String, String, Option<String>, String, Option<String>, At, At, bool);
    read EntriesByList = "queries/entries_by_list.sql": (&'a str, Option<RowId>, Option<&'a str>, i64) -> (RowId, String, String, String, Vec<String>, Option<i64>, Option<String>, String, String, Option<String>, String, Option<String>, At, At, bool);
    read RatingOf = "queries/rating_of.sql": (&'a str) -> (String, String, i32, String, String, String, Option<String>, Option<String>);
    write PutRating = "queries/put_rating.sql": (&'a str, &'a str, &'a str, i32, &'a str, &'a str, i32, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, bool) -> (String);
    read RatingCases = "queries/rating_cases.sql": (&'a str, i32) -> (String, bool);
    write QueueRating = "queries/queue_rating.sql": (&'a str) -> ();
    write QueueReviews = "queries/queue_reviews.sql": (i64) -> ();
    read RatingDue = "queries/rating_due.sql": (i64) -> (String);
    write RatingDone = "queries/rating_done.sql": (&'a str) -> ();
    write AddCompleted = "queries/add_completed.sql": (&'a str, &'a str, Option<&'a str>, Option<&'a str>, i64, At, Option<&'a str>) -> ();
    read MonitorFrom = "queries/monitor_from.sql": (&'a str) -> (Option<At>, Option<At>, At);
    write ClaimHourly = "queries/claim_hourly.sql": (At, i64) -> (Option<String>, Option<String>);
    write ClaimDaily = "queries/claim_daily.sql": (At, i64) -> (Option<String>, Option<String>);
    write PutRun = "queries/put_run.sql": (&'a str, At, i64, i64, bool) -> ();
    write PutAlert = "queries/put_alert.sql": (RowId, &'a str, &'a str, At, At, RowId, &'a str) -> (bool);
    write PrepareReport = "queries/prepare_report.sql": (RowId, RowId, &'a str, &'a str, i64) -> ();
    read ReportView = "queries/report_view.sql": (RowId, &'a str) -> (RowId, RowId, Vec<String>, Vec<String>, Vec<String>, String, At, String, Option<String>, String);
    read Reports = "queries/reports.sql": (&'a str, Option<&'a str>, Option<RowId>, i64) -> (RowId, RowId, Vec<String>, Vec<String>, Vec<String>, String, At, String, Option<String>, String);
    write SetReport = "queries/set_report.sql": (RowId, &'a str, Option<&'a str>) -> ();
    read ReportsLate = "queries/reports_late.sql": (i64) -> (RowId, bool);
    write ReportTold = "queries/report_told.sql": (RowId, bool) -> ();
    write RestrictLater = "queries/restrict_later.sql": (&'a str) -> ();
    read RestrictDue = "queries/restrict_due.sql": (i64) -> (String);
    write RestrictDone = "queries/restrict_done.sql": (&'a str) -> ();
    write AssignNew = "queries/assign_new.sql": (RowId, &'a str) -> ();
    write Follows = "queries/follows.sql": (RowId, RowId) -> ();
    read ListCaseRows = "queries/list_case_rows.sql": (&'a str, &'a [String], Option<&'a str>, Option<&'a str>, Option<RowId>, i64) -> (RowId, String, String, Option<String>, String, Option<String>, i32, At);
    read ViewCase = "queries/view_case.sql": (RowId, &'a str) -> (String, String, Option<String>, String, Option<String>, Option<String>, i32, At);
    read ViewMore = "queries/view_more.sql": (RowId) -> (Vec<String>, Option<String>, Option<At>, Option<At>, Option<String>, Vec<String>, Option<String>);
    read EvidenceOf = "queries/evidence_of.sql": (RowId) -> (String, String, String, At);
    read LinksOf = "queries/links_of.sql": (RowId) -> (RowId, String);
    write AddEvidenceRow = "queries/add_evidence_row.sql": (RowId, &'a str, &'a str, &'a str) -> ();
    write AddLink = "queries/add_link.sql": (RowId, RowId, &'a str) -> ();
    read PreviousCase = "queries/previous_case.sql": (&'a str, &'a str) -> (RowId);
    write GiveBack = "queries/give_back.sql": (i32) -> ();
    write SoonerCase = "queries/sooner_case.sql": (RowId, i64) -> ();
    write RaiseOverdue = "queries/raise_overdue.sql": () -> ();
    write PutLink = "queries/put_link.sql": (&'a str, &'a str, &'a [String], &'a str, &'a str) -> ();
    /// Records who has opened a case by hand.
    write AddCaseOpening = "queries/add_case_opening.sql": (RowId, &'a str, &'a str) -> ();
    /// The own parties of these persons of the staff.
    read OwnParties = "queries/own_parties.sql": (&'a [String]) -> (String,);

    read StaffLinks = "queries/staff_links.sql": (Option<&'a str>, Option<&'a str>, i64) -> (String, String, Vec<String>);
    read LeftToWait = "queries/left_to_wait.sql": (RowId, i32) -> (i64);
    write WaitCase = "queries/wait_case.sql": (RowId, At, i32) -> ();
    write ResumeCase = "queries/resume_case.sql": (RowId) -> ();
    write AddRequest = "queries/add_request.sql": (RowId, RowId, &'a str, Option<&'a str>, &'a [String], At, &'a str) -> ();
    read OpenRequest = "queries/open_request.sql": (RowId) -> (RowId);
    read RequestById = "queries/request_by_id.sql": (RowId) -> (RowId, String, Option<String>, Vec<String>, At, String);
    write EndRequest = "queries/end_request.sql": (RowId, &'a str) -> ();
    read RequestsDue = "queries/requests_due.sql": (i64) -> (RowId, RowId);
    read AnsweredPieces = "queries/answered_pieces.sql": (RowId, &'a str) -> (bool);
    read HeldOverdue = "queries/held_overdue.sql": (i64) -> (RowId);
    read KeptByMovement = "queries/kept_by_movement.sql": (&'a str) -> (RowId, String, String, i64, At, String);
    read KeptByRestriction = "queries/kept_by_restriction.sql": (RowId) -> (String, String, String, i64, At, String, bool, String);
    read Keepable = "queries/keepable.sql": (&'a str, &'a str, &'a str, i32, &'a str, i64, &'a str) -> (i64);
    write AddKept = "queries/add_kept.sql": (&'a str, RowId, &'a str, &'a str, &'a str, i64, &'a str, i32) -> (At);
    write SetKept = "queries/set_kept.sql": (RowId, i64) -> ();
    write FreeDueNow = "queries/free_due_now.sql": (RowId,) -> ();
    write SetFree = "queries/set_free.sql": (RowId) -> ();
    write Prolong = "queries/prolong.sql": (RowId, At) -> ();
    write AddProlongation = "queries/add_prolongation.sql": (RowId, At, RowId, &'a str, &'a str, &'a str) -> ();
    lock(60) LockKept = "queries/lock_kept.sql": (&'a [RowId]) -> (RowId);
    read ToFree = "queries/to_free.sql": (i64) -> (RowId);
}
