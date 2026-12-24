// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "connector", list = ALL;
    write PutRegistration = "queries/put_registration.sql":
        (&'a str, &'a [String], &'a str, &'a [u8], &'a str, &'a str, &'a str, &'a [u8]) -> ();
    write DropOperations = "queries/drop_operations.sql": (&'a str) -> ();
    write PutOperations = "queries/put_operations.sql": (&'a str, &'a str) -> ();
    write AddHealth = "queries/add_health.sql": (&'a str, At) -> ();
    write SetUse = "queries/set_use.sql": (&'a str, &'a str) -> ();
    write LockHealth = "queries/lock_health.sql": (&'a str) -> (String, Option<String>, i32, i32, RowId);
    write SetHealth = "queries/set_health.sql":
        (&'a str, &'a str, Option<&'a str>, i32, i32, &'a str, At, bool) -> ();
    read FindRegistration = "queries/find_registration.sql":
        (&'a str) -> (String, String, String, Vec<u8>, Vec<u8>, Vec<String>, Vec<String>);
    read FindStatus = "queries/find_status.sql": (&'a str) -> (Option<String>);
    read ListRoutesQuery = "queries/list_routes.sql": (&'a str) -> (String);
}
