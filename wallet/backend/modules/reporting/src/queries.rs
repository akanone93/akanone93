// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

kit_db::queries! {
    module = "reporting", list = ALL;
    write ApplyFact = "queries/apply_fact.sql":
        (&'a str, &'a str, i64, &'a str, &'a str, &'a str, i64) -> (String);
    read Totals = "queries/totals.sql": (&'a str, &'a str, &'a str) -> (String, String, i64, i64);
}
