// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId, queries};

/// A payee as the database gives it.
pub(crate) type PayeeRow = (
    String,
    String,
    String,
    bool,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i32,
    i32,
    String,
    String,
);

queries! {
    module = "transfer", list = ALL;
    write InsertKey = "queries/insert_key.sql": (&'a str, &'a str, RowId, Digest) -> ();
    read ReadKey = "queries/read_key.sql": (&'a str, &'a str, RowId, Digest) -> (bool, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str) -> ();
    write CountLookup = "queries/count_lookup.sql": (&'a str, Digest, i64, i64) -> (bool, i64);
    read Blocked = "queries/blocked.sql": (&'a str, &'a str) -> (bool);
    read MayFind = "queries/may_find.sql": (&'a str, &'a str, &'a str) -> (bool);
    read PayeeById = "queries/payee_by_id.sql": (&'a str, &'a str) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    read PayeeByHash = "queries/payee_by_hash.sql": (&'a str, Digest) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    read ListRows = "queries/list_payees.sql": (&'a str, &'a str, bool, i64) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    write InsertPayee = "queries/insert_payee.sql": (&'a str, &'a str, &'a str, Digest, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a str, bool) -> ();
    write ChangeTarget = "queries/change_target.sql": (&'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a str) -> ();
    write DropCheck = "queries/drop_check.sql": (&'a str,) -> ();
    write SavePayee = "queries/save_payee.sql": (&'a str, Option<&'a str>) -> ();
    write RemoveRow = "queries/remove_payee.sql": (&'a str, &'a str) -> ();
    read CheckById = "queries/check_by_id.sql": (RowId,) -> (String, Option<String>, Option<String>, Option<Digest>, Digest, Option<Digest>, i64, String, String);
    write InsertCheck = "queries/insert_check.sql": (RowId, &'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>, Option<Digest>, Digest, Option<Digest>) -> ();
    write SetLastCheck = "queries/set_last_check.sql": (&'a str, RowId) -> ();
    read Instant = "queries/instant.sql": (&'a str,) -> (bool);
    write SetInstant = "queries/set_instant.sql": (&'a str, bool) -> ();
    write InsertPrepared = "queries/insert_prepared.sql": (&'a str, &'a str, Option<&'a str>, Option<RowId>, bool, &'a str, i64, &'a str) -> ();
    read PreparedOf = "queries/prepared_of.sql": (&'a str,) -> (String, Option<String>, i64, String, String);
    write LinkMovement = "queries/link_movement.sql": (&'a str, &'a str) -> ();
    read LinkOf = "queries/link_of.sql": (&'a str, &'a str) -> (bool);
    write Complete = "queries/complete.sql": (&'a str, &'a str) -> ();
    write PayPayee = "queries/pay_payee.sql": (&'a str,) -> ();
    read Evidence = "queries/evidence.sql": (&'a str,) -> (String, String, String, String, Option<String>, Option<String>, String, String, bool, String, String);
    write AddSchedule = "queries/add_schedule.sql": (&'a str,) -> (String);
    write SetMandate = "queries/set_mandate.sql": (&'a str, &'a str, bool) -> ();
    write Activate = "queries/activate.sql": (&'a str, &'a str) -> ();
    read ScheduleRow = "queries/schedule.sql": (&'a str, Option<&'a str>) -> (String);
    read ScheduleRows = "queries/schedules.sql": (&'a str, &'a str, i64) -> (String);
    read DueDates = "queries/due_dates.sql": (&'a str, i32) -> (String);
    read MoveDates = "queries/move_dates.sql": (&'a str, &'a str, &'a str) -> (String);
    write SetSchedule = "queries/set_schedule.sql": (&'a str, Option<&'a str>, &'a str, Option<&'a str>, &'a str, i32) -> (String);
    write ChangeSchedule = "queries/change_schedule.sql": (&'a str, &'a str, &'a str, i64, i64, &'a str, &'a str, bool, &'a str, i32) -> ();
    read ApprovalUsed = "queries/approval_used.sql": (&'a str,) -> (bool);
    read Waiting = "queries/waiting.sql": (i64,) -> (String, String);
    write OpenRuns = "queries/open_runs.sql": (&'a str, i32, i32, &'a str, i32) -> (String);
    write ClaimRuns = "queries/claim_runs.sql": (&'a str, i32, &'a str, i32, i32) -> (String);
    read RunRow = "queries/run.sql": (&'a str, i32) -> (String);
    write MarkRun = "queries/mark_run.sql": (&'a str, i32, i32, i32, &'a str) -> ();
    write RunQuoted = "queries/run_quote.sql": (&'a str, i32, &'a str, i32) -> ();
    write RunMovement = "queries/run_movement.sql": (&'a str, i32, &'a str) -> ();
    write EndRun = "queries/end_run.sql": (&'a str, i32, &'a str, Option<&'a str>, Option<&'a str>, i32, Option<&'a str>) -> (String);
    write Finish = "queries/finish.sql": (i32,) -> (i32);
    read Ending = "queries/ending.sql": (i64,) -> (String, String);
    write Ended = "queries/ended.sql": (&'a str,) -> ();
    write AddRequest = "queries/add_request.sql": (&'a str, i64, i64) -> (String);
    write HoldRequest = "queries/hold_request.sql": (&'a str, &'a str, &'a str) -> (String);
    write RequestMoved = "queries/request_moved.sql": (&'a str, Option<&'a str>, bool) -> (String);
    write CloseRequest = "queries/close_request.sql": (&'a str, &'a str, &'a str) -> (String);
    write RemindRow = "queries/remind_request.sql": (&'a str, &'a str) -> (String);
    write ExpireRequests = "queries/expire_requests.sql": (i32,) -> (i32);
    write AddSplit = "queries/add_split.sql": (&'a str, i64, i64) -> (String);
    write CloseSplit = "queries/close_split.sql": (&'a str, &'a str) -> (bool);
    read RequestView = "queries/request_view.sql": (&'a str, &'a str) -> (String);
    read RequestsReceived = "queries/requests_received.sql": (&'a str, &'a str, i64) -> (String);
    read RequestsSent = "queries/requests_sent.sql": (&'a str, &'a str, i64) -> (String);
    read SplitView = "queries/split_view.sql": (&'a str, &'a str) -> (String);
    write Block = "queries/block.sql": (&'a str, &'a str) -> ();
    write HoldReturn = "queries/hold_return.sql": (&'a str, &'a str, &'a str) -> (String);
    write AddRecall = "queries/add_recall.sql": (&'a str, &'a str, &'a str, &'a str, i64, i64) -> (String);
    write CloseRecall = "queries/close_recall.sql": (&'a str, &'a str, &'a str) -> (String);
    write HoldRecall = "queries/hold_recall.sql": (&'a str, &'a str, &'a str, &'a str) -> (String);
    write ReturnMoved = "queries/return_moved.sql": (&'a str, Option<&'a str>) -> (String);
    write LapseRecalls = "queries/lapse_recalls.sql": (i32,) -> (String);
    read Arrival = "queries/arrival.sql": (&'a str, &'a str, &'a str) -> (String);
    read StaleReturns = "queries/stale_returns.sql": (&'a str,) -> (String);
    read RequestParty = "queries/request_party.sql": (&'a str,) -> (Option<String>,);
    read ScheduleParty = "queries/schedule_party.sql": (&'a str,) -> (String,);
    read RecallParty = "queries/recall_party.sql": (&'a str,) -> (String,);
    read RecallView = "queries/recall_view.sql": (&'a str, &'a str) -> (String);
    read RecallsOf = "queries/recalls_of.sql": (&'a str, &'a str, &'a str, i64) -> (String);
    write Unblock = "queries/unblock.sql": (&'a str, &'a str) -> ();
    write ClaimQuote = "queries/claim_quote.sql": (&'a str, &'a str, Digest) -> ();
    write ClaimMoved = "queries/claim_moved.sql": (&'a str, &'a str, &'a str, i32) -> (String);
    write MatchClaim = "queries/match_claim.sql": (&'a str, &'a str, &'a str, &'a str) -> (String);
    read ClaimOffers = "queries/claim_offers.sql": (&'a str, &'a str, &'a str) -> (String);
    write RemitQuote = "queries/remit_quote.sql": (&'a str, &'a str) -> ();
    write RemitReported = "queries/remit_report.sql": (&'a str, Option<&'a str>, Option<i64>, Option<&'a str>, &'a str) -> (String);
    write RemitCancel = "queries/remit_cancel.sql": (&'a str, Option<&'a str>) -> (String);
    read NetworkTerms = "queries/network_terms.sql": (&'a str, &'a str) -> (String, String, String);
    read NetworkRecallsDue = "queries/network_recalls_due.sql": (&'a str, i64) -> (String, String, String);
    write AddRecallSent = "queries/add_recall_sent.sql": (&'a str,) -> ();
    read RemitReturnDue = "queries/remit_return_due.sql": (&'a str,) -> (String, i64, String, i64, String, bool);
    read RemitReturnsOpen = "queries/remit_returns_open.sql": (&'a str, i64) -> (String,);
    write AddRemitReturn = "queries/add_remit_return.sql": (&'a str, &'a str, i64, &'a str) -> ();
    read RemitView = "queries/remit_view.sql": (&'a str,) -> (String, String);
    read Obligations = "queries/obligations.sql": (&'a str,) -> (String);
    write CloseParty = "queries/close_party.sql": (&'a str, &'a str) -> (bool);
    read LinkView = "queries/link_view.sql": (&'a str, Digest, &'a str) -> (String);
    write AddNetworkRequest = "queries/add_network_request.sql": (&'a str, i64) -> (String);
    write SetFindableOf = "queries/set_findable.sql": (&'a str, &'a str) -> ();
    read WalletUses = "queries/wallet_uses.sql": (&'a str,) -> (String, String, String);
}
