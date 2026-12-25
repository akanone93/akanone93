// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

type Text<'a> = Option<&'a str>;

kit_db::queries! {
    module = "savings", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, &'a str) -> (String);
    write NewGoal = "queries/new_goal.sql":
        (RowId, RowId, Option<RowId>, RowId, &'a str, &'a str, i64, i64, Text<'a>, Text<'a>, bool,
         &'a str, &'a str, i64) -> (String, Option<RowId>);
    write SetPot = "queries/set_pot.sql": (RowId, RowId) -> ();
    read GoalById = "queries/goal_by_id.sql": (RowId) -> (String);
    read GoalsOf = "queries/goals_of.sql": (RowId, Option<RowId>, i64) -> (String);
    write ChangeGoal = "queries/change_goal.sql":
        (RowId, Option<RowId>, Text<'a>, Option<i64>, Option<i64>, Text<'a>, Text<'a>, Option<bool>) -> (String);
    write CloseGoal = "queries/close_goal.sql": (RowId) -> ();
    write AskExit = "queries/ask_exit.sql": (RowId, RowId, i64) -> (String);
    write TakeBackExit = "queries/take_back_exit.sql": (RowId, RowId) -> (String);
    write HandOver = "queries/hand_over.sql": (RowId) -> (i64);
    write HoldsGoal = "queries/holds_goal.sql": (RowId, RowId) -> (bool);
    write NoteEntry = "queries/note_entry.sql": (RowId, RowId, i64, &'a str) -> (RowId);
    write ReachGoal = "queries/reach_goal.sql": (RowId, i64) -> (i64);
    read NetSaved = "queries/net_saved.sql": (RowId, &'a str) -> (i64);
    write PlanMandate = "queries/plan_mandate.sql":
        (RowId, Option<RowId>, &'a str, &'a str) -> (String);
    write ApplyRule = "queries/apply_rule.sql": (&'a str) -> (String);
    write EndRules = "queries/end_rules.sql": (RowId, Option<RowId>) -> (i64);
    write RetireMandates = "queries/retire_mandates.sql": () -> (String);
    write MandateEnded = "queries/mandate_ended.sql": (RowId) -> (String);
    write PlanRuns = "queries/plan_runs.sql": (&'a str, &'a str) -> (i64);
    write PlanRoundups = "queries/plan_roundups.sql": (&'a str) -> (i64);
    write NotePayment = "queries/note_payment.sql": (RowId, RowId, i64, &'a str) -> (String);
    write NoteReturn = "queries/note_return.sql": (RowId) -> (String);
    write NoteIncome = "queries/note_income.sql": (RowId, RowId, i64, &'a str) -> (String);
    write ClaimRun = "queries/claim_run.sql": (RowId, &'a str) -> (String);
    write SendRun = "queries/send_run.sql": (RowId, &'a str, i64) -> (String);
    write FinishRun = "queries/finish_run.sql":
        (RowId, &'a str, &'a str, Text<'a>, Option<RowId>, i64) -> (String);
    read RuleById = "queries/rule_by_id.sql": (RowId) -> (String);
    write RuleInTx = "queries/rule_in_tx.sql": (RowId) -> (String);
    read RulesOf = "queries/rules_of.sql": (RowId) -> (String);
    read PlannedRules = "queries/planned_rules.sql": (Option<RowId>) -> (String);
    read OpenRuns = "queries/open_runs.sql": () -> (String);
    write NoteDays = "queries/note_days.sql": (&'a str) -> (i64);
    write ClaimPosting = "queries/claim_posting.sql":
        (RowId, RowId, &'a str, &'a str, i64, i64) -> (String);
    write FinishPosting = "queries/finish_posting.sql": (RowId, Option<RowId>) -> (String);
    write NoteRate = "queries/note_rate.sql": (&'a str, i64, &'a str) -> (String);
    read InterestTotals = "queries/interest_totals.sql": (RowId, &'a str) -> (String);
    read InterestGoals = "queries/interest_goals.sql": (Option<RowId>, Option<RowId>) -> (String);
    read OpenPostings = "queries/open_postings.sql": (Option<RowId>) -> (String);
    read StatementDays = "queries/statement_days.sql": (RowId, &'a str, &'a str) -> (String);
    read StatementPostings = "queries/statement_postings.sql":
        (RowId, &'a str, &'a str) -> (String);
    read Notices = "queries/notices.sql": () -> (String);
    write NewDeposit = "queries/new_deposit.sql": (&'a str) -> (String);
    write SettleDeposit = "queries/settle_deposit.sql": (RowId, &'a str, &'a str) -> (String);
    write ClaimClosing = "queries/claim_closing.sql":
        (RowId, &'a str, i64, i64, i64, &'a str) -> (String);
    write EndClosing = "queries/end_closing.sql": (RowId, bool) -> (String);
    write ChooseMaturity = "queries/choose_maturity.sql": (RowId, &'a str, &'a str) -> (String);
    write Mature = "queries/mature.sql": (&'a str) -> (String);
    write NoteMaturing = "queries/note_maturing.sql": (&'a str, i64) -> (String);
    write SetCertificate = "queries/set_certificate.sql": (RowId, RowId) -> (String);
    write DepositInTx = "queries/deposit_in_tx.sql": (RowId) -> (String);
    write RenewDeposit = "queries/renew_deposit.sql": (RowId, RowId) -> (String);
    read DepositByKey = "queries/deposit_by_key.sql": (&'a str) -> (String);
    read DepositById = "queries/deposit_by_id.sql": (RowId) -> (String);
    read DepositByCode = "queries/deposit_by_code.sql": (&'a str) -> (String);
    read DepositsOf = "queries/deposits_of.sql": (RowId, Option<RowId>, i64) -> (String);
    read WaitingDeposits = "queries/waiting_deposits.sql": () -> (String);
}
