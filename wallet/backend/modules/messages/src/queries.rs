// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

/// What a claim gives: the delivery and what is needed to write its text.
pub(crate) type Claimed = (
    RowId,
    String,
    i32,
    i32,
    i32,
    bool,
    RowId,
    String,
    String,
    bool,
    String,
    String,
    Vec<u8>,
    bool,
    bool,
);

kit_db::queries! {
    module = "message", list = ALL;
    read FindMessage = "queries/find_message.sql": (&'a str, RowId, &'a str) -> (RowId, Vec<u8>);
    write InsertMessage = "queries/insert_message.sql":
        (RowId, &'a str, &'a [u8], RowId, &'a str, &'a str, &'a str, &'a str, bool, &'a str,
         &'a str, &'a [u8], i64) -> ();
    write InsertDelivery = "queries/insert_delivery.sql": (RowId, &'a str, bool, i64, i64, i32) -> ();
    write FailMessage = "queries/fail_message.sql": (RowId) -> ();
    write QueueMessage = "queries/queue_message.sql": (RowId) -> ();
    write Settle = "queries/settle.sql": (RowId) -> (String);
    write Claim = "queries/claim.sql": (i64) -> (RowId, String, i32, i32, i32, bool, RowId,
        String, String, bool, String, String, Vec<u8>, bool, bool);
    write Outcome = "queries/outcome.sql":
        (RowId, &'a str, i32, i32, &'a str, &'a str, &'a str, &'a [u8], i64, i32, i32) -> (String);
    write Receipt = "queries/receipt.sql":
        (&'a str, &'a str, bool, i64, i32, &'a [i32]) -> (RowId, String, String);
    write Shown = "queries/shown.sql": (RowId, RowId) -> (Option<String>);
    write Expire = "queries/expire.sql": () -> (i32);
    write TakeCode = "queries/take_code.sql":
        (&'a str, &'a [u8], RowId, &'a [u8], i32, i32) -> (String, RowId, i64);
    write NoteDomain = "queries/note_domain.sql": (&'a str, bool) -> ();
    read DomainOk = "queries/domain_ok.sql": (&'a str) -> (bool);
    read Person = "queries/person.sql": (RowId, &'a str)
        -> (Option<Vec<String>>, bool, bool, bool, Option<RowId>, Option<Vec<u8>>, i64);
    read Preferences = "queries/preferences.sql": (RowId) -> (String, Vec<String>, bool, bool);
    read PreferenceVersion = "queries/preference_version.sql": (RowId) -> (i64, Option<String>);
    write NextVersion = "queries/next_version.sql": (RowId, i64) -> (i64);
    write BumpVersion = "queries/bump_version.sql": (RowId, i64) -> (i64);
    write PutPreference = "queries/put_preference.sql":
        (RowId, &'a str, &'a [&'a str], bool, bool) -> ();
    write RegisterPush = "queries/register_push.sql":
        (RowId, RowId, &'a [u8], &'a [u8], &'a str) -> (String);
    write DropPush = "queries/drop_push.sql": (RowId) -> ();
    write PushFailed = "queries/push_failed.sql": (RowId, i32) -> (String);
    write TakeOffer = "queries/take_offer.sql": (RowId, i64, RowId, i32) -> (bool);
    write Spend = "queries/spend.sql": (i64, Option<i64>) -> (i32);
    write PutFact = "queries/put_fact.sql": (RowId, &'a str, bool, bool) -> ();
    read Fact = "queries/fact.sql": (RowId) -> (String, bool, bool);
    write PutEmailCode = "queries/put_email_code.sql": (RowId, &'a [u8], &'a [u8], i64, i32) -> ();
    write TryEmail = "queries/try_email.sql": (RowId, &'a [u8]) -> (bool);
    write ConfirmAddress = "queries/confirm_email.sql": (RowId, &'a [u8]) -> (bool);
    write EndCode = "queries/end_code.sql": (&'a str, &'a str) -> ();
    write InsertWithheld = "queries/insert_withheld.sql": (&'a str, RowId, &'a str, &'a str) -> ();
    lock(1) LockMessage = "queries/lock_message.sql": (&'a [RowId]) -> (RowId, String, bool);
    read FindResend = "queries/find_resend.sql": (&'a str) -> (RowId, String, i32);
    read CountResends = "queries/count_resends.sql": (RowId) -> (i64);
    write InsertResend = "queries/insert_resend.sql": (RowId, &'a str, &'a str, i64) -> (i32);
}
