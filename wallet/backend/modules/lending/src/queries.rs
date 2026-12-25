// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::queries;

queries! {
    module = "lending", list = ALL;
    read Used = "queries/used.sql": (&'a str, &'a str, &'a str) -> (i64, i64);
    write Reserve = "queries/reserve.sql": (&'a str, &'a str, &'a str, &'a str, i64, i64, i64, i64) -> (Option<i64>, i64);
}
