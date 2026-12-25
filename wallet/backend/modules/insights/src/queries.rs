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
         &'a [Option<String>]) -> (String, String);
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
}
