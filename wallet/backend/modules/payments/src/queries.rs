// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId, queries};

queries! {
    module = "payment", list = ALL;
    write InsertKey = "queries/insert_key.sql": (&'a str, &'a str, RowId, Digest) -> ();
    read ReadKey = "queries/read_key.sql": (&'a str, &'a str, RowId, Digest) -> (bool, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str) -> ();
    write LockCatalogue = "queries/lock_catalogue.sql": () -> (bool);
    write Refreshed = "queries/refreshed.sql": (i64) -> (bool);
    write NewVersion = "queries/new_version.sql": (i32) -> (i32);
    write Removal = "queries/removal.sql": (&'a str) -> (i64, i64, i64);
    write UpsertBillers = "queries/upsert_billers.sql": (&'a str, i32) -> ();
    write StopMissing = "queries/stop_missing.sql": (&'a str) -> ();
    write RestoreReturned = "queries/restore_returned.sql": (i32) -> ();
    write UpsertProducts = "queries/upsert_products.sql": (&'a str, i32) -> ();
    write WithdrawMissing = "queries/withdraw_missing.sql": (i32) -> ();
    read BillerById = "queries/biller_by_id.sql": (&'a str) -> (String, String, String, String, i32, Option<String>, Option<String>, String, Option<i64>, Option<i64>, bool, bool, bool, bool, bool);
    read BillerRows = "queries/biller_rows.sql": (Option<&'a str>, Option<&'a str>, Option<&'a str>, bool) -> (String, String, String, String);
    read ProductRows = "queries/product_rows.sql": (&'a str) -> (String, String, i64, String, String);
    write SetState = "queries/set_state.sql": (&'a str, &'a str, &'a str, &'a str) -> (String);
    write CountCheck = "queries/count_check.sql": (&'a str, RowId, i32) -> (bool);
    write InsertLookup = "queries/insert_lookup.sql": (RowId, &'a str, &'a str, i32, &'a str, Digest, &'a str, Option<&'a str>, Option<&'a str>, Option<i64>, &'a str, Option<&'a str>, i64) -> (String, String);
    read LookupOf = "queries/lookup_of.sql": (RowId, &'a str) -> (String, String, Digest, String, Option<String>, Option<String>, Option<i64>, String, Option<String>, bool);
    write InsertMismatch = "queries/insert_mismatch.sql": (RowId, &'a str) -> ();
    write BillState = "queries/bill_state.sql": (Digest, &'a str, bool, bool, Option<RowId>) -> (String);
    write InsertPurchase = "queries/insert_purchase.sql": (RowId, &'a str, &'a str, &'a str, Option<&'a str>, Option<RowId>, &'a str, Digest, &'a str, Digest, bool, i64, &'a str, &'a str, &'a str) -> ();
    read PurchaseById = "queries/purchase_by_id.sql": (RowId, &'a str) -> (String, String, String, String, i64, String, String, Option<String>);
    write PurchaseByQuote = "queries/purchase_by_quote.sql": (&'a str) -> (RowId, String, String, String, Option<String>, String, i64, String, bool);
    read ExpiredOfBill = "queries/expired_of_bill.sql": (Digest) -> (String);
    take TakeOpen = "queries/take_open.sql": (i64) -> (String);
    write Submit = "queries/submit.sql": (RowId, &'a str) -> ();
    write Abandon = "queries/abandon.sql": (RowId) -> ();
    write Succeed = "queries/succeed.sql": (RowId, &'a str) -> ();
    write Fail = "queries/fail.sql": (RowId, &'a str, &'a str) -> ();
    write AwaitToken = "queries/await_token.sql": (RowId) -> ();
    read PurchasePage = "queries/purchase_page.sql": (&'a str, Option<RowId>, i64) -> (RowId, String, String, String, i64, String, String, Option<String>, Option<String>, Option<String>, String);
    write Flag = "queries/flag.sql": (i64, i64, i64) -> (String, i64);
    write Recover = "queries/recover.sql": (i64, i64, i64) -> ();
    read Statistics = "queries/statistics.sql": (&'a str, i64) -> (i64, i64, i64, i64, i64);
    take TakeDue = "queries/take_due.sql": (i64, i64) -> (RowId, String, String, Option<String>, bool, bool, i32, bool, i64, Option<String>);
    write NextAsk = "queries/next_ask.sql": (RowId, Option<i64>) -> ();
    write StoreRefs = "queries/store_refs.sql": (RowId, Option<&'a str>, Option<&'a str>) -> ();
    write ReadyToken = "queries/ready_token.sql": (RowId, &'a [u8], Option<&'a str>, Option<&'a str>, &'a str, i64) -> ();
    write MissingToken = "queries/missing_token.sql": (RowId) -> ();
    read SealedOf = "queries/sealed_of.sql": (RowId) -> (Option<Vec<u8>>);
    read Unsent = "queries/unsent.sql": (i64) -> (RowId, String, Option<Vec<u8>>);
    read Untold = "queries/untold.sql": (i64) -> (RowId, String);
    write MarkSent = "queries/mark_sent.sql": (RowId) -> ();
    write MarkTold = "queries/mark_told.sql": (RowId) -> ();
    write PurgeTokens = "queries/purge_tokens.sql": (i64) -> ();
    read TokenOf = "queries/token_of.sql": (RowId) -> (String, String, bool, Option<String>, Option<Vec<u8>>, Option<String>, Option<String>, Option<String>);
    write CountResend = "queries/count_resend.sql": (RowId, RowId, i32) -> (i32);
    write InsertSaved = "queries/insert_saved.sql": (&'a str, &'a str, &'a str, &'a str, Digest, &'a str, Option<&'a str>, bool) -> ();
    read SavedOne = "queries/saved_one.sql": (&'a str, &'a str, Digest) -> (String, String, String, Option<String>, bool);
    read SavedList = "queries/saved_list.sql": (&'a str, i64) -> (String, String, String, Option<String>, bool);
    write RemoveSaved = "queries/remove_saved.sql": (&'a str, &'a str) -> ();
    write FavouriteRoom = "queries/favourite_room.sql": (&'a str, Digest, i32) -> (bool);
    write InsertFavourite = "queries/insert_favourite.sql": (RowId, &'a str, &'a str, Digest, &'a str, Option<&'a str>, &'a str) -> ();
    read FavouriteOne = "queries/favourite_one.sql": (&'a str, Digest) -> (RowId, String, Option<String>, String);
    read FavouriteList = "queries/favourite_list.sql": (&'a str, i64) -> (RowId, String, Option<String>, String);
    write RemoveFavouriteRow = "queries/remove_favourite_row.sql": (RowId, &'a str) -> ();
    take TakeSaved = "queries/take_saved.sql": (i64, &'a str) -> (String, String, String, Digest, String);
    write StopParty = "queries/stop_party.sql": (&'a str, bool) -> ();
    write Looked = "queries/looked.sql": (&'a str, &'a str) -> ();
    write InsertReminder = "queries/insert_reminder.sql": (&'a str, Digest, &'a str, &'a str, i32) -> ();
    read BillerOfOperator = "queries/biller_of_operator.sql": (&'a str, &'a str) -> (String);
    read ProductById = "queries/product_by_id.sql": (&'a str) -> (String, i64, String, String);
    lock(1) LockKey = "queries/lock_key.sql": (&'a [RowId]) -> (RowId);
}
