// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId, queries};

/// A payee as the database gives it.
pub(crate) type PayeeRow = (
    String,
    String,
    String,
    bool,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i32,
    i32,
    String,
    String,
);

queries! {
    module = "transfer", list = ALL;
    write InsertKey = "queries/insert_key.sql": (&'a str, &'a str, RowId, Digest) -> ();
    read ReadKey = "queries/read_key.sql": (&'a str, &'a str, RowId, Digest) -> (bool, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str) -> ();
    write CountLookup = "queries/count_lookup.sql": (&'a str, Digest, i64, i64) -> (bool, i64);
    read Blocked = "queries/blocked.sql": (&'a str, &'a str) -> (bool);
    read MayFind = "queries/may_find.sql": (&'a str, &'a str, &'a str) -> (bool);
    read PayeeById = "queries/payee_by_id.sql": (&'a str, &'a str) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    write PayeeByHash = "queries/payee_by_hash.sql": (&'a str, Digest) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    read ListRows = "queries/list_payees.sql": (&'a str, &'a str, bool, i64) -> (String, String, String, bool, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, i32, String, String);
    write InsertPayee = "queries/insert_payee.sql": (&'a str, &'a str, &'a str, Digest, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a str, bool) -> ();
    write ChangeTarget = "queries/change_target.sql": (&'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a str) -> ();
    write DropCheck = "queries/drop_check.sql": (&'a str,) -> ();
    write SavePayee = "queries/save_payee.sql": (&'a str, Option<&'a str>) -> ();
    write RemoveRow = "queries/remove_payee.sql": (&'a str, &'a str) -> ();
    read CheckById = "queries/check_by_id.sql": (RowId,) -> (String, Option<String>, Option<String>, Option<Digest>, Digest, Option<Digest>, i64, String, String);
    write InsertCheck = "queries/insert_check.sql": (RowId, &'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>, Option<Digest>, Digest, Option<Digest>) -> ();
    write SetLastCheck = "queries/set_last_check.sql": (&'a str, RowId) -> ();
    read Instant = "queries/instant.sql": (&'a str,) -> (bool);
    write SetInstant = "queries/set_instant.sql": (&'a str, bool) -> ();
    write InsertPrepared = "queries/insert_prepared.sql": (&'a str, &'a str, Option<&'a str>, Option<RowId>, bool, &'a str, i64, &'a str) -> ();
    read PreparedOf = "queries/prepared_of.sql": (&'a str,) -> (String, Option<String>, i64, String, String);
    write LinkMovement = "queries/link_movement.sql": (&'a str, &'a str) -> ();
    read LinkOf = "queries/link_of.sql": (&'a str, &'a str) -> (bool);
    write Complete = "queries/complete.sql": (&'a str, &'a str) -> ();
    write PayPayee = "queries/pay_payee.sql": (&'a str,) -> ();
    read Evidence = "queries/evidence.sql": (&'a str,) -> (String, String, String, String, Option<String>, Option<String>, String, String, bool, String, String);
}
