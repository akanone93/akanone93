// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::queries;

queries! {
    module = "insight", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, i64) -> ();
    read Status = "queries/status.sql":
        (&'a str,) -> (String, i64, Option<String>, Option<String>, Option<String>);
    read OpenStatuses = "queries/open_statuses.sql":
        (&'a str, i32, i64) -> (String, String, Option<String>, Option<String>, bool);
    write Begin = "queries/begin.sql":
        (&'a str, &'a str) -> (String, i64);
    write End = "queries/end.sql":
        (&'a str, Option<&'a str>, i32) -> (bool,);
    write Erase = "queries/erase.sql":
        (&'a str,) -> (bool,);
    write Hold = "queries/hold.sql":
        (&'a str, i64) -> (bool,);
    write UpsertEntries = "queries/upsert_entries.sql":
        (&'a str, i64, i32, &'a [String], &'a [i16], &'a [&'a str], &'a [&'a str], &'a [i64],
         &'a [String], &'a [Option<String>], &'a [String], &'a [&'a str], &'a [&'a str],
         &'a [Option<String>], &'a [String]) -> (String, String);
    write Advance = "queries/advance.sql":
        (&'a str, i64, Option<&'a str>, Option<&'a str>, bool) -> (bool,);
    write AddRules = "queries/add_rules.sql": (i32, &'a str, i64, i64) -> ();
    read RulesDigest = "queries/rules_digest.sql": (i32,) -> (String,);
    read FindEntry = "queries/find_entry.sql":
        (&'a str, &'a str) -> (String, String, String, String, i64, String, String, String,
         Option<String>, i64, i16);
    write SetEntryCategory = "queries/set_category.sql":
        (&'a str, &'a str, &'a str) -> (String, String);
    write SetReceiverRule = "queries/set_receiver_rule.sql":
        (&'a str, &'a str, &'a str, i64) -> ();
    write SetReceiverEntries = "queries/set_receiver_entries.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String, String);
    write RemoveParts = "queries/remove_parts.sql": (&'a str, &'a str) -> ();
    write AddParts = "queries/add_parts.sql":
        (&'a str, &'a str, i64, &'a [String], &'a [i64]) -> ();
    read EntryParts = "queries/entry_parts.sql":
        (&'a str, &'a [String]) -> (String, String, i64);
    read Quality = "queries/quality.sql": () -> (i64, i64);
    read LatestRules = "queries/latest_rules.sql": () -> (i32, i64, i64);
    read Budgets = "queries/budgets.sql": (&'a str,) -> (String, String, String, i64, String, i16, Option<String>, Option<String>, bool, String,
         String, i64);
    read FindBudget = "queries/find_budget.sql": (&'a str, &'a str) -> (String, String, String, i64, String, i16, Option<String>, Option<String>, bool, String,
         String, i64);
    read Periods = "queries/periods.sql":
        (&'a str,) -> (String, String, i64, i64, bool, bool);
    read Spent = "queries/spent.sql":
        (&'a str, &'a str, &'a str, i64) -> (String, String, String, i64);
    write AddBudget = "queries/add_budget.sql":
        (&'a str, i64, &'a str, &'a str, i64, &'a str, i16, Option<&'a str>, Option<&'a str>,
         bool, &'a str, &'a str) -> (String,);
    write ChangeBudget = "queries/change_budget.sql":
        (&'a str, &'a str, i64, bool, &'a str) -> ();
    read Overlapping = "queries/overlapping.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, Option<&'a str>) -> (i64,);
    read LiveBudgets = "queries/live_budgets.sql": (&'a str,) -> (i64,);
    write StorePeriods = "queries/store_periods.sql":
        (&'a str, i64, &'a [String], &'a [String], &'a [String], &'a [i64], &'a [i64],
         &'a [i64], &'a [bool], &'a [bool]) -> ();
    write EndBudgets = "queries/end_budgets.sql": (&'a str, &'a str) -> ();
    read MonthSums = "queries/month_sums.sql":
        (&'a str, &'a str, &'a str, i64) -> (String, String, String, String, Option<String>, i64);
    read HistoryStart = "queries/history_start.sql": (&'a str,) -> (String,);
    read MonthEntries = "queries/month_entries.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>,
         Option<&'a str>, i64) -> (String, String, String, String, i64, String, String, String,
         Option<String>, i64, i16);
    read ExportRows = "queries/export.sql":
        (&'a str, &'a str, i64) -> (String, String, String, String, String, i64, i16, String,
         Option<String>);
    read ReceiverPayments = "queries/receiver_payments.sql":
        (&'a str, &'a [String], &'a str, i64) -> (String, String, String, i64, Option<String>);
    read Recurring = "queries/recurring.sql":
        (&'a str,) -> (String, String, String, String, i64, String, String, String,
         Option<String>);
    write AddRecurring = "queries/add_recurring.sql":
        (&'a str, i64, &'a str, &'a str, &'a str, Option<&'a str>, i64, &'a str, &'a str)
        -> (String,);
    write MoveRecurring = "queries/move_recurring.sql":
        (&'a str, &'a str, i64, &'a str, &'a str, Option<&'a str>) -> ();
    write DecideRecurring = "queries/set_recurring.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    write StopRecurring = "queries/stop_recurring.sql": (&'a str, &'a str, i32) -> ();
    read AccountStart = "queries/account_start.sql": (&'a str, &'a str) -> (Option<String>,);
    read DailySpending = "queries/daily_spending.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, i32) -> (i64,);
    write SaveForecast = "queries/save_forecast.sql":
        (&'a str, &'a str, &'a str, i64, &'a str, &'a str, bool, &'a [i64], &'a [i64],
         &'a [i64]) -> ();
    read LastForecast = "queries/last_forecast.sql":
        (&'a str, &'a str) -> (String, String, String, i64, i64, i64);
    write CompareForecast = "queries/compare_forecast.sql":
        (&'a str, &'a str, i64, &'a str, &'a str) -> ();
    write DropForecasts = "queries/drop_forecasts.sql": (&'a str, &'a str) -> (bool,);
    read Warned = "queries/warned.sql": (&'a str, &'a str, &'a str) -> (i64,);
    write AddWarning = "queries/add_warning.sql":
        (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    read ForecastErrors = "queries/forecast_errors.sql": (&'a str,) -> (String, i64, i64);
    read ScoreKey = "queries/score_key.sql":
        (&'a str, &'a str, &'a str)
        -> (String, String, Option<i32>, Option<i32>, Option<String>, Option<String>, bool);
    read ScoreUsed = "queries/score_used.sql": (&'a str, &'a str, &'a str) -> (i64,);
    read ScoreLast = "queries/score_last.sql": (&'a str,) -> (i32, i32, String, String);
    write ScoreAsk = "queries/score_ask.sql":
        (&'a str, &'a str, &'a str, &'a str, i64, &'a str, &'a str, i32) -> ();
    write ScoreForget = "queries/score_forget.sql": (&'a str,) -> ();
    write ScoreShown = "queries/score_shown.sql":
        (&'a str, &'a str, i32, i32, &'a str, &'a str) -> (String,);
    write ScoreFailed = "queries/score_failed.sql": (&'a str, &'a str) -> ();
    read Tips = "queries/tips.sql": (&'a str, &'a str) -> (String, bool, bool);
    write HideTip = "queries/dismiss_tip.sql": (&'a str, &'a str) -> (bool,);
    write AddTip = "queries/add_tip.sql": (&'a str, &'a str, i64, &'a str) -> ();
    write Rebuild = "queries/rebuild.sql": (&'a str, i64) -> (bool,);
    read Stale = "queries/stale.sql": (&'a str, i32) -> (bool,);
    read Due = "queries/due.sql": (&'a str, i32, i64) -> (String,);
    read Analysed = "queries/analysed.sql": (&'a str, i64) -> (String,);
}
