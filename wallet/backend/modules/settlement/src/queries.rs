// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::queries;

queries! {
    module = "settlement", list = ALL;
    read CrossedPage = "queries/crossed.sql": (&'a str, &'a str, &'a str, &'a str, &'a str) -> (String, String, i64, String, String, String, bool);
    read Differs = "queries/differs.sql": (&'a str,) -> (bool);
    read Signers = "queries/signers.sql": (&'a str,) -> (String, String);
    read PartiesOf = "queries/parties_of.sql": (&'a str,) -> (String);
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, &'a str, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, &'a str, &'a str, &'a str) -> ();
    write LockCounterparty = "queries/lock_counterparty.sql": (&'a str, &'a str) -> (String, String, String, bool, bool);
    read Counterparty = "queries/counterparty.sql": (&'a str, &'a str) -> (String, String, String, bool, bool);
    write PutCounterparty = "queries/put_counterparty.sql": (&'a str, &'a str, &'a str, &'a str, &'a str) -> ();
    write PutAgreement = "queries/put_agreement.sql": (&'a str, i32, i64, &'a str) -> ();
    read LastVersion = "queries/last_version.sql": (&'a str,) -> (i32);
    read VersionInForce = "queries/version_in_force.sql": (&'a str,) -> (i32, i32, i64, i32, i32, i64, String, Option<String>, bool, Option<i64>);
    read Version = "queries/version.sql": (&'a str, i32) -> (i32, i32, i64, i32, i32, i64, String, Option<String>, bool, Option<i64>);
    read Schedule = "queries/schedule.sql": (&'a str, i32) -> (String);
    read NextVersion = "queries/next_version.sql": (&'a str, i32) -> (i32, i64);
    read NewerFrom = "queries/newer_from.sql": (&'a str, i32) -> (i64);
    read OpenBatch = "queries/open_batch.sql": (&'a str, &'a str) -> (String, i32, i64, i32);
    write InsertOpen = "queries/insert_open.sql": (&'a str, &'a str, &'a str, i32) -> ();
    write InsertLines = "queries/insert_lines.sql": (&'a str, &'a str, &'a str) -> ();
    read KnownMovements = "queries/known_movements.sql": (&'a str, &'a str, &'a str) -> (i64);
    read PendingPayouts = "queries/pending_payouts.sql": (&'a str, &'a str) -> (i64);
    read History = "queries/history.sql": (&'a str, &'a str, i64, &'a str) -> (i64, i64, i64);
    read ReserveOpen = "queries/reserve_open.sql": (&'a str, &'a str, &'a str) -> (String, i64, i64, bool);
    write ReserveUpdate = "queries/reserve_update.sql": (&'a str, &'a str) -> ();
    write ReserveInsert = "queries/reserve_insert.sql": (&'a str, &'a str, &'a str, i64, &'a str, i32) -> ();
    write TakeCarried = "queries/take_carried.sql": (&'a str, &'a str, &'a str) -> (i64);
    read CarriedWaiting = "queries/carried_waiting.sql": (&'a str, &'a str) -> (i64);
    write CloseBatch = "queries/close_batch.sql": (&'a str, &'a str) -> ();
    write SetRequest = "queries/set_request.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    read RequestBatch = "queries/request_batch.sql": (&'a str, &'a str) -> (String, String);
    write Change = "queries/change.sql": (&'a str, &'a str, &'a str) -> (Option<String>, Option<String>);
    read Reading = "queries/reading.sql": (&'a str, &'a str, &'a str) -> (Option<String>);
    write Decide = "queries/decide.sql": (&'a str, &'a str) -> ();
    write Carry = "queries/carry.sql": (&'a str,) -> ();
    write CarryFailed = "queries/carry_failed.sql": (&'a str,) -> ();
    write Hold = "queries/hold.sql": (&'a str, &'a str) -> ();
    read Batch = "queries/batch.sql": (&'a str,) -> (String, Option<String>, Option<String>, Option<String>, Option<i64>, Option<String>);
    write LockBatches = "queries/lock_batches.sql": (&'a str,) -> (String, String, i64, bool, Option<i64>, Option<String>);
    write Approve = "queries/approve.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    write InsertPayout = "queries/insert_payout.sql": (&'a str, &'a str, &'a str) -> ();
    write StartPaying = "queries/start_paying.sql": (&'a str,) -> ();
    read LastPayout = "queries/last_payout.sql": (&'a str,) -> (i32, i64, String, String, String, Option<String>);
    write PayoutOutcome = "queries/payout_outcome.sql": (&'a str, i32, &'a str, Option<&'a str>, Option<&'a str>) -> ();
    write FinishPaying = "queries/finish_paying.sql": (&'a str, &'a str, Option<&'a str>) -> ();
    read PayoutByMovement = "queries/payout_by_movement.sql": (&'a str,) -> (String, i32, String, String);
    write MarkReturned = "queries/mark_returned.sql": (&'a str, i32) -> ();
    write AccountReturned = "queries/account_returned.sql": (&'a str, &'a str) -> ();
    write PutAccount = "queries/put_account.sql": (&'a str, &'a str, &'a str) -> ();
    write KeepAccount = "queries/keep_account.sql": (&'a str, &'a str, &'a str) -> ();
    write HoldSuspended = "queries/hold_suspended.sql": (&'a str,) -> (String);
    read Accounts = "queries/accounts.sql": (&'a str,) -> (String, String);
    read AccountOwner = "queries/account_owner.sql": (&'a str, &'a str) -> (String, bool);
    write EndByOwner = "queries/end_by_owner.sql": (&'a str, &'a str) -> ();
    write OlderWait = "queries/older_wait.sql": (&'a str, &'a str) -> ();
    write HoldToAccount = "queries/hold_to_account.sql": (&'a str,) -> (String,);
    read Currencies = "queries/currencies.sql": (&'a str,) -> (String,);
    write GuardDone = "queries/guard_done.sql": (&'a str, &'a str) -> ();
    read PendingEnds = "queries/pending_ends.sql": () -> (String, String);
    write EndAccount = "queries/end_account.sql": (&'a str, &'a str) -> ();
    write RetryFailed = "queries/retry_failed.sql": (&'a str,) -> ();
    write Suspend = "queries/suspend.sql": (&'a str, bool) -> ();
    write HoldAll = "queries/hold_all.sql": (&'a str,) -> (String);
    write EndContract = "queries/end_contract.sql": (&'a str, &'a str) -> ();
    read Waiting = "queries/waiting.sql": (i64, &'a str) -> (String, String);
    read ListBatchRows = "queries/list.sql": (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64) -> (String, String);
    read Lines = "queries/lines.sql": (&'a str, i64, i64) -> (String, i64);
    read Paper = "queries/paper.sql": (&'a str, i32) -> (String);
    read ReserveOf = "queries/reserve_of.sql": (&'a str,) -> (String);
}
