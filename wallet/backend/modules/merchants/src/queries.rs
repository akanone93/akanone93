// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module. A change and a reading each have one door in the database, which
//! knows them by name.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "merchants", list = ALL;
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    read Told = "queries/told.sql": (&'a str, Option<&'a str>) -> (String,);
    read Known = "queries/known.sql": (&'a str, &'a str, RowId, &'a str) -> (bool, String);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str) -> ();
    write Change = "queries/change.sql": (&'a str, &'a str, &'a str, &'a str) -> (Option<String>, Option<String>);
    read Reading = "queries/reading.sql": (&'a str, &'a str, &'a str, &'a str) -> (Option<String>,);
    read Facts = "queries/facts.sql": (&'a str,) -> (Option<String>,);
    read RefundFacts = "queries/refund_facts.sql": (RowId,) -> (Option<String>,);
    read Picture = "queries/picture.sql": (&'a str,) -> (Option<String>,);
    read Target = "queries/target.sql": (&'a str, At) -> (Option<String>,);
    read Checkout = "queries/checkout.sql": (&'a str, At) -> (Option<String>,);
    read Due = "queries/due.sql": (&'a str, At, i32) -> (Option<String>,);
    read PapersDue = "queries/papers_due.sql": (At, i32) -> (Option<String>,);
    write PaperTried = "queries/paper_tried.sql": (i64, At, &'a str) -> (bool,);
    write SetPaperRule = "queries/set_paper_rule.sql": (&'a str, &'a str, Option<i32>) -> (bool,);
    read OfParty = "queries/of_party.sql": (&'a str,) -> (Option<String>,);
    read Ties = "queries/ties.sql": (&'a str,) -> (String,);
    read File = "queries/file.sql": (&'a str,) -> (String, String);
    read Orders = "queries/orders.sql": (&'a str,) -> (String,);
    read PublicKey = "queries/public_key.sql": (&'a str,) -> (String,);
    read ShopKeys = "queries/shop_keys.sql": (&'a str,) -> (String,);
    read Selling = "queries/selling.sql": (&'a str, i64) -> (String,);
    read WalletUses = "queries/wallet_uses.sql": (&'a str,) -> (String, String, String);
}
