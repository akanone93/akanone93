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
    write InsertReversal = "queries/insert_reversal.sql": (&'a str, &'a str, &'a str, i64, bool) -> ();
    read UnsentReversals = "queries/unsent_reversals.sql": () -> (String, String, Option<String>, i64, String);
    write ReversalSent = "queries/reversal_sent.sql": (&'a str, &'a str) -> ();
}
