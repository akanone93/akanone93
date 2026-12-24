// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "message", list = ALL;
    read FindMessage = "queries/find_message.sql": (&'a str, RowId, &'a str) -> (RowId, Vec<u8>);
    write InsertMessage = "queries/insert_message.sql":
        (RowId, &'a str, &'a [u8], RowId, &'a str, &'a str, &'a str, &'a str, bool, &'a str,
         &'a str, &'a [u8], i64) -> ();
    write InsertDelivery = "queries/insert_delivery.sql": (RowId, &'a str, bool, i64, i64) -> ();
    write FailMessage = "queries/fail_message.sql": (RowId) -> ();
    write QueueMessage = "queries/queue_message.sql": (RowId) -> ();
    write Settle = "queries/settle.sql": (RowId) -> (String);
    write InsertWithheld = "queries/insert_withheld.sql": (&'a str, RowId, &'a str, &'a str) -> ();
    lock(1) LockMessage = "queries/lock_message.sql": (&'a [RowId]) -> (RowId, String, bool);
    read FindResend = "queries/find_resend.sql": (&'a str) -> (RowId, String, i32);
    read CountResends = "queries/count_resends.sql": (RowId) -> (i64);
    write InsertResend = "queries/insert_resend.sql": (RowId, &'a str, &'a str, i64) -> (i32);
}
