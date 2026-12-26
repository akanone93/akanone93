// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "agents", list = ALL;
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    read Known = "queries/known.sql": (&'a str, &'a str, RowId, &'a str) -> (bool, String);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str) -> ();
    read AgentOf = "queries/agent_of.sql": (&'a str,) -> (i64, String, String, Option<String>);
    read AgentByApplication = "queries/agent_by_application.sql": (&'a str,) -> (i64, String, String);
    read RecordJson = "queries/record_json.sql": (i64,) -> (String,);
    write InsertAgent = "queries/insert_agent.sql": (&'a str, &'a str, &'a str, Option<&'a str>, bool, &'a str, &'a str) -> (i64,);
    write LockAgent = "queries/lock_agent.sql": (i64,) -> (String,);
    write SetState = "queries/set_state.sql": (i64, &'a str, &'a str, Option<&'a str>) -> (i64,);
    write RecordCheck = "queries/record_check.sql": (i64, &'a str, bool, &'a str) -> ();
    read CanGoOn = "queries/can_go_on.sql": (i64, i64) -> (i64, String);
    read HeldDeposits = "queries/held_deposits.sql": (i64, i64) -> (i64, String, String);
    write DepositReturned = "queries/deposit_returned.sql": (i64,) -> ();
    read TrainingDue = "queries/training_due.sql": (i64, i64, i64) -> (i64, String, At);
    write Reminded = "queries/reminded.sql": (&'a str, &'a str) -> ();
    read ToTell = "queries/to_tell.sql": (&'a str, &'a str, i64, i64) -> (i64, String, String, At);
    write Told = "queries/told.sql": (&'a str, &'a str, &'a str) -> ();
    read Narrowed = "queries/narrowed.sql": (i64, i64) -> (String, At);
    read DayTotals = "queries/day_totals.sql": (i64,) -> (String, i64, i64);
    write AddPreparer = "queries/add_preparer.sql": (i64, &'a str) -> ();
    write SetPrepared = "queries/set_prepared.sql": (i64, &'a str) -> ();
    read ApprovalFacts = "queries/approval_facts.sql": (i64, Option<&'a str>) -> (bool, bool, bool, bool);
    read PreparedBy = "queries/prepared_by.sql": (i64, &'a str) -> (bool,);
    write AcceptContract = "queries/accept_contract.sql": (i64, &'a str) -> (i64,);
    write Approve = "queries/approve.sql": (i64, &'a str, Option<i64>, Option<&'a str>) -> (i64,);
    read DepositOf = "queries/deposit_of.sql": (i64,) -> (Option<String>, Option<i64>, Option<String>);
    write SetDepositWallet = "queries/set_deposit_wallet.sql": (i64, &'a str) -> ();
    write PassTraining = "queries/pass_training.sql": (&'a str, i64) -> ();
    read TrainingDone = "queries/training_done.sql": (&'a str,) -> (Option<At>, Option<At>);
    read Failures = "queries/failures.sql": (&'a str, i64, i64) -> (i64, Option<At>);
    write LockAttempts = "queries/lock_attempts.sql": (&'a str,) -> (String,);
    write InsertAttempt = "queries/insert_attempt.sql": (&'a str, &'a str, i32, bool) -> ();
    write InsertVisit = "queries/insert_visit.sql": (i64, Option<&'a str>, &'a str, &'a str, &'a str, &'a str, &'a str, bool, Option<&'a str>) -> (String,);
    write Unactivated = "queries/unactivated.sql": (i64, i64) -> (String,);
    write InsertOutlet = "queries/insert_outlet.sql": (&'a str, i64, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, bool, &'a str, Option<&'a str>) -> (String,);
    read OutletCount = "queries/outlet_count.sql": (i64,) -> (i64,);
    read OutletFacts = "queries/outlet_facts.sql": (&'a str, &'a str) -> (i64, String, String, String, String, Option<String>, Option<String>, String, bool, Option<String>);
    read OutletJson = "queries/outlet_json.sql": (&'a str,) -> (String,);
    write UpdateOutlet = "queries/update_outlet.sql": (&'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<bool>, Option<&'a str>, Option<&'a str>) -> (String,);
    write RequestMove = "queries/request_move.sql": (&'a str, &'a str, &'a str) -> (String,);
    read MoveFacts = "queries/move_facts.sql": (&'a str, Option<&'a str>) -> (String, Option<String>, bool);
    write DecideMove = "queries/decide_move.sql": (&'a str, bool) -> (String,);
    write SetOutlet = "queries/set_outlet.sql": (&'a str, &'a str, &'a str, Option<&'a str>, Option<At>, Option<&'a str>) -> (String,);
    write SuspendOutlets = "queries/suspend_outlets.sql": (i64, &'a str) -> (String,);
    write LiftOutlets = "queries/lift_outlets.sql": (i64, &'a str) -> (String,);
    write LiftAgent = "queries/lift_agent.sql": (i64, &'a str) -> (i64,);
    read OutletsOf = "queries/outlets_of.sql": (i64,) -> (String, String, Option<String>, bool);
    write OpenReady = "queries/open_ready.sql": (i64,) -> (String,);
    write CloseOutlets = "queries/close_outlets.sql": (i64,) -> ();
    write SetFloatWallet = "queries/set_float_wallet.sql": (&'a str, &'a str) -> ();
    read Unrestricted = "queries/unrestricted.sql": (i64,) -> (String, String, bool);
    write SetRestricted = "queries/set_restricted.sql": (&'a str, bool) -> ();
    write ResumeDue = "queries/resume_due.sql": (i64,) -> (String, String);
    write Bind = "queries/bind.sql": (&'a str, &'a str, &'a str) -> (String,);
    write Unbind = "queries/unbind.sql": (&'a str, &'a str) -> (String, String);
    write UnbindEverywhere = "queries/unbind_everywhere.sql": (&'a str,) -> (String,);
    read Bound = "queries/bound.sql": (&'a str, &'a str) -> (bool,);
    write VoidCodes = "queries/void_codes.sql": (&'a str,) -> ();
    write IssueCode = "queries/issue_code.sql": (&'a str, &'a str) -> (String,);
    read AssistantJson = "queries/assistant_json.sql": (&'a str, &'a str) -> (String,);
    write AddAssistant = "queries/add_assistant.sql": (&'a str, &'a str, &'a str, i64, i64, &'a str, &'a str) -> (String,);
    write ChangeAssistant = "queries/change_assistant.sql": (&'a str, &'a str, &'a str, i64, i64, &'a str, &'a str, bool) -> (String,);
    write RemoveAssistant = "queries/remove_assistant.sql": (&'a str, &'a str) -> (String,);
    read AssistantCount = "queries/assistant_count.sql": (i64, &'a str) -> (i64,);
    write LockRow = "queries/lock_row.sql": (&'a str,) -> (String,);
    write EndPayoutRef = "queries/end_payout_ref.sql": (i64,) -> ();
    read PayoutRef = "queries/payout_ref.sql": (i64,) -> (Option<String>,);
    write InsertFlow = "queries/insert_flow.sql": (&'a str, &'a str, At, i64) -> ();
    read Spent = "queries/spent.sql": (&'a str, i64) -> (i64, i64);
    read HourFlow = "queries/hour_flow.sql": (&'a str, i64) -> (At, i64);
    write SetWarned = "queries/set_warned.sql": (&'a str, bool) -> (String,);
    read Warned = "queries/warned.sql": (&'a str,) -> (bool, Option<String>);
}
