// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "operations", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a [u8], Option<&'a str>) -> (String);
    write CountSearch = "queries/count_search.sql": (RowId, &'a str, &'a str, i32) -> ();
    write KeepResult = "queries/keep_result.sql": (RowId, i32, Option<&'a str>) -> ();
    write PutItem = "queries/put_item.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, i16, &'a str, Option<i64>, i64) -> ();
    read ItemOrigin = "queries/item_origin.sql": (&'a str) -> (String, String, Option<String>);
    write WithdrawItem = "queries/withdraw_item.sql": (&'a str, &'a [String]) -> (String, String);
    write FreeIdle = "queries/free_idle.sql": (i64) -> ();
    take ClaimFirst = "queries/claim_first.sql": (&'a [String], &'a str) -> (String);
    read ItemHolder = "queries/item_holder.sql": (&'a str) -> (String, Option<String>);
    read OpenItems = "queries/open_items.sql": (&'a [String]) -> (String, Option<String>);
    read ReadItem = "queries/read_item.sql":
        (&'a str, i32) -> (String, String, Option<String>, i16, String, i64, String,
            Option<String>, Option<i64>, String, i64);
    read OwnParties = "queries/own_parties.sql": (&'a [String], &'a str, &'a str) -> (String);
}
