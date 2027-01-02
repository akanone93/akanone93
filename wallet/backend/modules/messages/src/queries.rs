// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{At, RowId};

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

/// A message as the inbox reads it.
pub(crate) type EntryRow = (
    RowId,
    String,
    String,
    String,
    String,
    String,
    String,
    Vec<u8>,
    String,
    At,
    At,
    Option<At>,
    Vec<String>,
);
/// The first document of a message.
pub(crate) type LetterRow = (String, Vec<u8>, At, Option<At>, Option<At>, Option<At>);
/// A delivery as staff see it.
pub(crate) type StatusDelivery = (
    RowId,
    String,
    i32,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    Option<At>,
    Option<At>,
);

/// A campaign as stored.
pub(crate) type CampaignRow = (
    RowId,
    String,
    String,
    i64,
    i64,
    String,
    i32,
    Option<At>,
    String,
    String,
    Option<String>,
    i64,
);
/// Campaign, trial or not, sent, delivered, failed, skipped.
pub(crate) type TallyRow = (RowId, bool, i64, i64, i64, i64);

kit_db::queries! {
    module = "message", list = ALL;
    read FindMessage = "queries/find_message.sql": (&'a str, RowId, &'a str) -> (RowId, Vec<u8>);
    write InsertMessage = "queries/insert_message.sql":
        (RowId, &'a str, &'a [u8], RowId, &'a str, &'a str, &'a str, &'a str, bool, &'a str,
         &'a str, &'a [u8], i64, i64, Option<RowId>) -> ();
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
    read Inbox = "queries/inbox.sql": (RowId, RowId, Option<&'a str>, i64)
        -> (RowId, String, String, String, String, String, String, Vec<u8>, String, At, At,
            Option<At>, Vec<String>);
    read EntryOf = "queries/entry.sql": (RowId, RowId)
        -> (RowId, String, String, String, String, String, String, Vec<u8>, String, At, At,
            Option<At>, Vec<String>);
    read PersonalPage = "queries/personal_page.sql": (RowId, RowId, i64)
        -> (RowId, String, String, String, String, String, String, Vec<u8>, String, At, At,
            Option<At>, Vec<String>);
    write PartReserve = "queries/part_reserve.sql": (RowId, RowId, &'a str) -> ();
    read PartOf = "queries/part_of.sql": (RowId) -> (RowId, String, bool, bool);
    write PartStored = "queries/part_stored.sql": (RowId,) -> ();
    write PartRemoved = "queries/part_removed.sql": (RowId,) -> ();
    write PartClosed = "queries/part_closed.sql": (RowId, RowId) -> ();
    read Unread = "queries/unread.sql": (RowId) -> (i64);
    read Letter = "queries/letter.sql": (RowId)
        -> (String, Vec<u8>, At, Option<At>, Option<At>, Option<At>);
    read Document = "queries/document.sql": (RowId, &'a str, Option<RowId>)
        -> (Vec<u8>, At, Option<At>);
    write InsertDocument = "queries/insert_document.sql":
        (RowId, i32, &'a str, &'a [u8], At, Option<At>) -> ();
    write MarkRead = "queries/mark_read.sql": (RowId, &'a [RowId], Option<RowId>)
        -> (Option<Vec<RowId>>);
    write ConfirmRead = "queries/confirm_read.sql": (RowId, RowId, Option<RowId>) -> (bool);
    write Erase = "queries/erase.sql": (RowId) -> (i32);
    write Retire = "queries/retire.sql": (i64) -> ();
    read Status = "queries/status.sql": (Option<RowId>, Option<RowId>, RowId, i64)
        -> (RowId, RowId, String, String, String, Option<At>);
    read StatusDeliveries = "queries/status_deliveries.sql": (&'a [RowId])
        -> (RowId, String, i32, Option<String>, Option<String>, String, Option<String>,
            Option<At>, Option<At>);
    write InsertCampaign = "queries/insert_campaign.sql":
        (RowId, &'a str, &'a str, &'a str, i32, Option<At>, i64, &'a str, &'a str) -> ();
    read DraftCampaign = "queries/draft_campaign.sql": () -> (RowId, String);
    read Campaigns = "queries/campaigns.sql": (Option<RowId>, RowId, Option<&'a str>, i64)
        -> (RowId, String, String, i64, i64, String, i32, Option<At>, String, String,
            Option<String>, i64);
    read Tallies = "queries/tallies.sql": (&'a [RowId]) -> (RowId, bool, i64, i64, i64, i64);
    read Live = "queries/live.sql": (RowId) -> (String);
    write CampaignAudience = "queries/campaign_audience.sql": (RowId, &'a [RowId]) -> (bool);
    write CampaignTrial = "queries/campaign_trial.sql": (RowId) -> (bool);
    write CampaignApprove = "queries/campaign_approve.sql":
        (RowId, &'a str, &'a str, i64) -> (String);
    write CampaignControl = "queries/campaign_control.sql":
        (RowId, &'a str, Option<i64>) -> (String);
    write CampaignTake = "queries/campaign_take.sql": (bool) -> (RowId, RowId, String, String);
    write CampaignMade = "queries/campaign_made.sql": (RowId, RowId, Option<RowId>) -> (bool);
    write CampaignHealth = "queries/campaign_health.sql": (RowId, i32) -> (bool);
    write EndCode = "queries/end_code.sql": (&'a str, &'a str) -> ();
    write InsertWithheld = "queries/insert_withheld.sql": (&'a str, RowId, &'a str, &'a str) -> ();
    lock(1) LockMessage = "queries/lock_message.sql": (&'a [RowId]) -> (RowId, String, bool);
    read FindResend = "queries/find_resend.sql": (&'a str) -> (RowId, String, i32);
    read CountResends = "queries/count_resends.sql": (RowId) -> (i64);
    write InsertResend = "queries/insert_resend.sql": (RowId, &'a str, &'a str, i64) -> (i32);
}
