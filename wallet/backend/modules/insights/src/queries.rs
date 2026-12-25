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
}
