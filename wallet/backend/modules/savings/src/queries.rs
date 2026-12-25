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
}
