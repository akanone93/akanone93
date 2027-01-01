// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{RowId, queries};

queries! {
    module = "cards", list = ALL;
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, &'a str, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, &'a str, &'a str, Option<&'a str>) -> ();
    write LockHolder = "queries/lock_holder.sql": (&'a str,) -> (i64,);
    lock(20) LockCard = "queries/lock_card.sql": (&'a [RowId]) -> (String,);
    read ReadCard = "queries/read_card.sql": (&'a str,) -> (String,);
    read HolderOf = "queries/holder_of.sql": (&'a str,) -> (String,);
    read CardByRef = "queries/card_by_ref.sql": (&'a str, &'a str) -> (String,);
    read ListCards = "queries/list_cards.sql": (&'a str, &'a str, i64) -> (String,);
    read CountLive = "queries/count_live.sql": (&'a str,) -> (i64,);
    read ReplacementOf = "queries/replacement_of.sql": (&'a str,) -> (String,);
    write InsertCard = "queries/insert_card.sql": (&'a str,) -> ();
    write SaveCard = "queries/save_card.sql": (&'a str, &'a str) -> ();
    read AnySuccessor = "queries/any_successor.sql": (&'a str,) -> (String,);
    read DueCards = "queries/due_cards.sql": (&'a str, &'a str) -> (String,);
    read ReadControls = "queries/read_controls.sql": (&'a str,) -> (Option<i64>, Option<i64>, Option<i64>, String, i64);
    write SaveControls = "queries/save_controls.sql": (&'a str, Option<i64>, Option<i64>, Option<i64>, &'a str) -> ();
    read DatabaseNow = "queries/database_now.sql": () -> (i64,);
    write InsertAuthorisation = "queries/insert_authorisation.sql": (&'a str, &'a str) -> ();
    read FindAuthorisation = "queries/find_authorisation.sql": (&'a str, &'a str, &'a str) -> (String, bool);
    write SaveAuthorisation = "queries/save_authorisation.sql": (&'a str, &'a str) -> ();
    read Spent = "queries/spent.sql": (&'a str, &'a str, &'a str) -> (i64, i64, i64);
    read UsedOnce = "queries/used_once.sql": (&'a str,) -> (i64,);
    read ListAuthorisationsOf = "queries/list_authorisations.sql": (&'a str, &'a str, i64) -> (String,);
    read OpenAuthorisations = "queries/open_authorisations.sql": (&'a str,) -> (String,);
    read DueHolds = "queries/due_holds.sql": (i64,) -> (String,);
    read FindClearing = "queries/find_clearing.sql": (&'a str, &'a str, &'a str) -> (bool,);
    write InsertClearing = "queries/insert_clearing.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    read DueClearings = "queries/due_clearings.sql": () -> (String, Option<String>, Option<String>, bool, bool);
    write ClearingBooked = "queries/clearing_booked.sql": (&'a str, &'a str) -> ();
    write InsertDebt = "queries/insert_debt.sql": (&'a str, &'a str, &'a str, Option<&'a str>, &'a str, &'a str, &'a str, i64, i64) -> ();
    read InDebt = "queries/in_debt.sql": (&'a str,) -> (i64,);
    read OldestDebts = "queries/oldest_debts.sql": () -> (String, String, String, String, String);
    write OpenAttempt = "queries/open_attempt.sql": (&'a str,) -> ();
    read ReadAttempt = "queries/read_attempt.sql": (&'a str,) -> (i64, i64);
    write AttemptTaken = "queries/attempt_taken.sql": (&'a str, i32, i64) -> ();
    read PendingStandIns = "queries/pending_standins.sql": () -> (String,);
    read FindOnline = "queries/find_online.sql": (&'a str, &'a str, &'a str) -> (String, bool);
    read ReadOnline = "queries/read_online.sql": (&'a str,) -> (String,);
    write InsertOnline = "queries/insert_online.sql": (&'a str, &'a str) -> ();
    write SaveOnline = "queries/save_online.sql": (&'a str, &'a str, Option<i64>, bool) -> ();
    read OpenOnline = "queries/open_online.sql": (i64,) -> (String,);
    read FindToken = "queries/find_token.sql": (&'a str, &'a str) -> (String,);
    read ListTokensOf = "queries/list_tokens.sql": (&'a str,) -> (String,);
    write SaveToken = "queries/save_token.sql": (&'a str,) -> ();
    read DeadTokens = "queries/dead_tokens.sql": () -> (String, Option<String>, String, Option<String>, Option<String>, Option<String>);
    write HolderTokens = "queries/holder_tokens.sql": (&'a str,) -> ();
    read Recurring = "queries/recurring.sql": (&'a str,) -> (String, Option<String>, String, String, String, i64, i64, i64);
    read DisputedPayment = "queries/disputed_payment.sql": (&'a str, &'a str) -> (String,);
    read DisputedClearing = "queries/disputed_clearing.sql": (&'a str, &'a str, &'a str) -> (String,);
    read DisputesOf = "queries/disputes_of.sql": (&'a str, &'a str) -> (String, String);
    read ReadDispute = "queries/read_dispute.sql": (&'a str,) -> (String,);
    read DisputeByRef = "queries/dispute_by_ref.sql": (&'a str, &'a str) -> (String,);
    read DueDisputes = "queries/due_disputes.sql": () -> (String,);
    write InsertDispute = "queries/save_dispute.sql": (&'a str,) -> ();
    write UpdateDispute = "queries/update_dispute.sql": (&'a str, &'a str) -> ();
    write InsertTopUp = "queries/insert_topup.sql": (&'a str, &'a str, &'a str, &'a str, i64, i64) -> ();
    read ReadTopUp = "queries/read_topup.sql": (&'a str,) -> (String, String, String, i64, i64, String);
    read TopUpSums = "queries/topup_sums.sql": (&'a str, &'a str, i64) -> (i64, i64, i64, Option<i64>);
    write SaveTopUp = "queries/save_topup.sql": (&'a str, &'a str, Option<&'a str>, Option<i64>) -> ();
    read OpenTopUps = "queries/open_topups.sql": () -> (String,);
    read HolderCards = "queries/holder_cards.sql": (&'a str,) -> (String,);
    read Obligations = "queries/obligations.sql": (&'a str,) -> (String, String);
    write InsertReversal = "queries/insert_reversal.sql": (&'a str, &'a str, &'a str, i64, bool) -> ();
    read UnsentReversals = "queries/unsent_reversals.sql": () -> (String, String, Option<String>, i64, String);
    write ReversalSent = "queries/reversal_sent.sql": (&'a str, &'a str) -> ();
    lock(20) LockCash = "queries/lock_cash.sql": (&'a [RowId]) -> (String,);
    read CashByNumber = "queries/cash_by_number.sql": (&'a str,) -> (String,);
    read OpenCash = "queries/open_cash.sql": (&'a str,) -> (String,);
    read CashOrders = "queries/cash_orders.sql": (&'a str,) -> (String,);
    write InsertCash = "queries/insert_cash.sql": (&'a str,) -> ();
    write SaveCash = "queries/save_cash.sql": (&'a str, &'a str) -> ();
    read DueCash = "queries/due_cash.sql": (i64,) -> (String,);
    read FindCashQuestion = "queries/find_cash_question.sql": (&'a str, &'a str, &'a str) -> (bool, Option<String>);
    write InsertCashQuestion = "queries/insert_cash_question.sql": (&'a str, &'a str, &'a str, Option<&'a str>, i64) -> ();
    read CashQuestionOf = "queries/cash_question_of.sql": (&'a str,) -> (String, String);
    write CashTries = "queries/cash_tries.sql": (&'a str, &'a str, i64, i64) -> (i32,);
    write CashWrong = "queries/cash_wrong.sql": (&'a str, &'a str) -> ();
    read WalletUses = "queries/wallet_uses.sql": (&'a str,) -> (String, String, String);
}
