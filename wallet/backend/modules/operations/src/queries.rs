// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "operations", list = ALL;
    write CountSearch = "queries/count_search.sql": (RowId, &'a str, &'a str, i32) -> ();
    write KeepResult = "queries/keep_result.sql": (RowId, i32, Option<&'a str>) -> ();
    read OwnParties = "queries/own_parties.sql": (&'a [String], &'a str, &'a str) -> (String);
}
