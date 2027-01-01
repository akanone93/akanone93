// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::queries;

queries! {
    module = "market", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    write InsertPartner = "queries/insert_partner.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, Option<&'a str>, &'a str) -> ();
    write CheckPartner = "queries/check_partner.sql":
        (&'a str,) -> ();
    read PartnerOwner = "queries/partner_owner.sql":
        (&'a str,) -> (String, String);
    write LockPartner = "queries/lock_partner.sql":
        (&'a str,) -> (String, String, Vec<String>, bool);
    write ApprovePartner = "queries/approve_partner.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, i64, i64, i64, &'a str, Option<&'a [i64]>) -> ();
    write ActivatePartner = "queries/activate_partner.sql":
        (&'a str, Option<&'a str>, &'a str, &'a str, i64) -> ();
    write ReviewPartner = "queries/review_partner.sql":
        (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    write EndPartner = "queries/end_partner.sql":
        (&'a str, &'a str, Option<&'a str>, &'a str) -> ();
    write SuspendPartner = "queries/suspend_partner.sql":
        (&'a str, &'a str, Option<&'a str>, &'a str, &'a [&'a str]) -> ();
    write RestorePartner = "queries/restore_partner.sql":
        (&'a str, &'a str, &'a str, &'a str, bool, i64) -> ();
    write OverduePartners = "queries/overdue_partners.sql":
        (i64, i64) -> (String,);
    write PartnerOfParty = "queries/partner_of_party.sql":
        (&'a str,) -> (String, String);
    write PutContacts = "queries/put_contacts.sql":
        (&'a str, &'a str, &'a str, &'a str, Option<&'a str>) -> ();
    read WaysOf = "queries/ways_of.sql":
        (&'a str,) -> (Option<String>, Option<String>);
    read DeletingPartner = "queries/deleting_partner.sql":
        (&'a str, &'a str) -> (String,);
    write LevelsAlert = "queries/levels_alert.sql":
        (&'a str, i64) -> (bool,);
    read ListedCategories = "queries/listed_categories.sql":
        (Option<i64>,) -> (String,);
    read PartnerRecord = "queries/partner_record.sql":
        (&'a str, bool) -> (String,);
    read ListPartners = "queries/list_partners.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, i64) -> (String, String);
    write Destination = "queries/destination.sql":
        (&'a str,) -> (String, Option<String>);
    write ClearTestCustomers = "queries/clear_test_customers.sql":
        (&'a str,) -> ();
    write AddTestCustomers = "queries/add_test_customers.sql":
        (&'a str, &'a str, i64, i64) -> ();
    write EndTestKeys = "queries/end_test_keys.sql":
        (&'a str,) -> ();
    read TestCustomers = "queries/test_customers.sql":
        (&'a str,) -> (String,);
    read TestKeys = "queries/test_keys.sql":
        (&'a str,) -> (String,);
    read KeyOwner = "queries/key_owner.sql":
        (&'a str, &'a str) -> (String,);
    read AppOwner = "queries/app_owner.sql":
        (&'a str,) -> (String, String, String);
    write LockApp = "queries/lock_app.sql":
        (&'a str,) -> (String, String, Vec<String>);
    write InsertApp = "queries/insert_app.sql":
        (&'a str, &'a str, &'a str) -> ();
    write LockVersion = "queries/lock_version.sql":
        (&'a str, i32) -> (String, i32, String, i32);
    read Newest = "queries/newest.sql":
        (&'a str,) -> (i32, i32, String);
    write InsertVersion = "queries/insert_version.sql":
        (&'a str, i32, i32, &'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str], i32, &'a [&'a str], &'a str, Option<&'a str>) -> ();
    write UpdateDraft = "queries/update_draft.sql":
        (&'a str, i32, i32, &'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str], i32, &'a [&'a str], &'a str, Option<&'a str>) -> ();
    read ArtifactTaken = "queries/artifact_taken.sql":
        (&'a str, &'a str, i32) -> (bool,);
    read DraftToSubmit = "queries/draft_to_submit.sql":
        (&'a str, i32) -> (i32, String, String, Vec<String>, Vec<String>, Vec<String>, String);
    write Submit = "queries/submit.sql":
        (&'a str, i32, &'a str, &'a [&'a str]) -> ();
    write Testing = "queries/testing.sql":
        (&'a str, i32) -> ();
    write Review = "queries/review.sql":
        (&'a str, i32, &'a str, &'a str, &'a str, &'a [&'a str], &'a [&'a str]) -> ();
    read Versions = "queries/versions.sql":
        (&'a str,) -> (String,);
    read Version = "queries/version.sql":
        (&'a str, i32) -> (String,);
    write Gate = "queries/gate.sql":
        (&'a str,) -> (String, String, bool);
    write Offered = "queries/offered.sql":
        (&'a str, &'a str) -> (i32, String, bool, String, i32, Vec<String>, Vec<String>, String, Vec<String>, String);
    read RollingOther = "queries/rolling_other.sql":
        (&'a str,) -> (bool,);
    write StartRollout = "queries/start_rollout.sql":
        (&'a str, i32, &'a [i32], i64) -> ();
    write DueSteps = "queries/due_steps.sql":
        (i64,) -> (String, i32, i32);
    write NextStep = "queries/next_step.sql":
        (&'a str, i32) -> ();
    write RetireOlder = "queries/retire_older.sql":
        (&'a str, i32) -> (i32,);
    write GoLive = "queries/go_live.sql":
        (&'a str, i32) -> ();
    write StopApp = "queries/stop_app.sql":
        (&'a str, &'a str, &'a str) -> ();
    write StopVersions = "queries/stop_versions.sql":
        (&'a str, &'a str) -> (i32,);
    write JoinStoppers = "queries/join_stoppers.sql":
        (&'a str, &'a str) -> ();
    write StopVersion = "queries/stop_version.sql":
        (&'a str, i32, &'a str) -> ();
    write Stoppers = "queries/stoppers.sql":
        (&'a str, i32) -> (Vec<String>,);
    write ResumeApp = "queries/resume_app.sql":
        (&'a str, &'a str, &'a str) -> ();
    write MarkResumed = "queries/mark_resumed.sql":
        (&'a str,) -> ();
    write ResumeVersions = "queries/resume_versions.sql":
        (&'a str, i32, &'a str, &'a str) -> (i32,);
    read RollingConflict = "queries/rolling_conflict.sql":
        (&'a str, i32) -> (bool,);
    write PartnerApps = "queries/partner_apps.sql":
        (&'a str,) -> (String,);
    write RetirePartnerRolling = "queries/retire_partner_rolling.sql":
        (&'a str, &'a str) -> ();
    write RetirePartner = "queries/retire_partner.sql":
        (&'a str,) -> (String, i32);
    write AddReport = "queries/add_report.sql":
        (&'a str, &'a str, i64, i64, i64) -> ();
    read Window = "queries/window.sql":
        (&'a str, i64) -> (i64, i64, i64);
    read PartnerOfCaller = "queries/partner_of_caller.sql":
        (&'a str,) -> (String, String);
    read CodeContent = "queries/code_content.sql":
        (&'a str, &'a str, &'a str) -> (bool,);
    write MakeCode = "queries/make_code.sql":
        (&'a str, &'a str, i64, &'a [&'a str], &'a [&'a str], &'a str, &'a str, &'a str, i64, &'a str) -> (String, Option<String>, Option<String>);
    read PeekCode = "queries/peek_code.sql":
        (&'a str, &'a str) -> (String, Vec<String>);
    write UseCode = "queries/use_code.sql":
        (&'a str, &'a str) -> (String, Option<String>, Option<String>, Option<Vec<String>>, Option<String>);
    read AccessOfNumber = "queries/access_of_number.sql":
        (&'a str, &'a str) -> (String,);
    read SharedScopes = "queries/shared_scopes.sql":
        (&'a str, &'a str) -> (String,);
    write LockShared = "queries/lock_shared.sql":
        (&'a str, &'a str) -> (String,);
    write EndAccess = "queries/end_access.sql":
        (&'a str, &'a str, Option<&'a str>, &'a [&'a str], i64) -> (String, String);
    write ConfirmDeletionOf = "queries/confirm_deletion.sql":
        (&'a str, &'a str) -> (String,);
    write OverdueDeletions = "queries/overdue_deletions.sql":
        (i64,) -> (String,);
    write AddReview = "queries/add_review.sql":
        (&'a str, &'a str) -> ();
    read WaitingReviews = "queries/waiting_reviews.sql":
        (i64,) -> (String, String);
    write CloseReview = "queries/close_review.sql":
        (&'a str,) -> ();
    write AddNotice = "queries/add_notice.sql":
        (&'a str, &'a str, &'a str, &'a str) -> ();
    read WaitingNotices = "queries/waiting_notices.sql":
        (i64, i64) -> (String, String, String, String, bool);
    write CloseNotice = "queries/close_notice.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> ();
    read ListAccessOf = "queries/list_access.sql":
        (&'a str,) -> (String,);
    read DataRequests = "queries/data_requests.sql":
        (&'a str, Option<&'a str>, i64) -> (String, String);
    write RequestPaymentOf = "queries/request_payment.sql":
        (&'a str, &'a str, &'a str, &'a str, i64, &'a str, Option<&'a str>, Option<&'a str>, i64) -> (String, Option<String>, Option<String>);
    read PaymentState = "queries/payment_state.sql":
        (&'a str, &'a str) -> (String,);
    write LockRequest = "queries/lock_request.sql":
        (Option<&'a str>, Option<&'a str>) -> (String, String, String, String, Option<String>,
            Option<String>, Option<String>, String, i64, i64, bool, bool);
    write CancelRequest = "queries/cancel_request.sql":
        (&'a str,) -> ();
    write ReviewRequest = "queries/review_request.sql":
        (&'a str, &'a str, &'a str, &'a str, i64, Option<&'a str>) -> ();
    write SubmitRequest = "queries/submit_request.sql":
        (&'a str, &'a str) -> ();
    write FinishRequest = "queries/finish_request.sql":
        (&'a str, &'a str, i64) -> ();
    write NumberPayer = "queries/number_payer.sql":
        (&'a str, &'a str, &'a str) -> (bool,);
    read PaymentParties = "queries/payment_parties.sql":
        (&'a str,) -> (String, Option<String>, Option<i64>);
    read ShopOf = "queries/shop_of.sql":
        (&'a str,) -> (Option<String>,);
    write ReserveRefund = "queries/reserve_refund.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, i64, &'a str) -> (String, Option<String>, Option<String>, Option<String>);
    write FinishRefund = "queries/finish_refund.sql":
        (&'a str, bool, i64, Option<&'a str>) -> (String,);
    write ExpireRequests = "queries/expire_requests.sql":
        (i64,) -> (String, String);
    read ListPaymentRows = "queries/list_payments.sql":
        (&'a str, Option<&'a str>, i64) -> (String, String);
    write InsertMandate = "queries/insert_mandate.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, i64, i64, &'a str, &'a str) -> ();
    read MandateOf = "queries/mandate.sql":
        (&'a str,) -> (String, String, String, String, i64, i64, String, bool, String, Option<String>, Option<String>);
    write LockMandate = "queries/lock_mandate.sql":
        (&'a str,) -> (String, String, String);
    write EndMandateOf = "queries/end_mandate.sql":
        (&'a str,) -> ();
    write TakeCharge = "queries/take_charge.sql":
        (&'a str, &'a str, &'a str, &'a str, i64, &'a str) -> (String, Option<String>);
    write FinishCharge = "queries/finish_charge.sql":
        (&'a str, bool, i64, Option<&'a str>) -> (String,);
    read Listed = "queries/listed.sql":
        (Option<&'a str>, Option<i64>, &'a str, &'a str, Option<i64>, Option<i64>, Option<&'a str>, &'a [&'a str], i64, i64) -> (bool, i64, i64, String, String, String);
    write PutPaidPlaceRow = "queries/put_paid_place.sql":
        (&'a str, &'a str, Option<&'a str>, Option<&'a str>, bool, i64, &'a str, &'a str, &'a str) -> (String, Option<i32>, Option<String>, Option<String>);
    read Statement = "queries/statement.sql":
        (&'a str, &'a str, &'a str, i64) -> (String,);
    read Health = "queries/health.sql":
        (&'a str,) -> (String,);
    write PutCampaign = "queries/put_campaign.sql":
        (bool, &'a str, Option<&'a str>, &'a str, &'a str, &'a str, &'a str)
            -> (String, Option<String>);
    write PauseOfferOf = "queries/pause_offer.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    read ListOfferRows = "queries/list_offers.sql":
        (&'a str, Option<&'a str>, &'a [&'a str], &'a [&'a str], Option<&'a str>, i64)
            -> (String, String);
    read ListAllOfferRows = "queries/list_all_offers.sql":
        (Option<&'a str>, i64) -> (String, String);
    read OfferReport = "queries/offer_report.sql":
        (&'a str,) -> (String,);
    read AnyOffer = "queries/any_offer.sql":
        (&'a str, &'a str, &'a str) -> (bool,);
    read MatchingOffers = "queries/matching_offers.sql":
        (&'a str, &'a str, &'a str, i64, &'a str, Option<&'a str>, &'a [&'a str], &'a [&'a str])
            -> (String, String);
    write ForgetCalls = "queries/forget_calls.sql":
        (i64,) -> (i64,);
    write GrantBenefits = "queries/grant_benefits.sql":
        (&'a [&'a str], &'a [&'a str], &'a str, &'a str, &'a str, i64, &'a str, i64, &'a str,
            Option<&'a str>, &'a [&'a str], &'a [&'a str]) -> (String, String);
    write IssueCoupons = "queries/issue_coupons.sql":
        (&'a [&'a str], &'a [&'a str], &'a str, &'a str, &'a str, i64, &'a str, &'a str,
            Option<&'a str>, &'a [&'a str], &'a [&'a str]) -> (String,);
    write LinkSource = "queries/link_source.sql":
        (&'a str, &'a str, i64, &'a str, &'a str) -> (String,);
    write StartRewards = "queries/start_rewards.sql":
        (i64,) -> (String, String, String, Option<String>, String, i64);
    write FinishReward = "queries/finish_reward.sql":
        (&'a str, bool, i64, &'a str) -> (String, String, String, String, i64, i64, bool, i64);
    write FinishTake = "queries/finish_take.sql":
        (&'a str, bool) -> (i64,);
    write StartTakes = "queries/start_takes.sql":
        (i64,) -> (String, String, String, i64);
    write StartRedemptions = "queries/start_redemptions.sql":
        (i64,) -> (String, String, String, i64, String, i64, String, Option<String>);
    write MakeReferralLink = "queries/make_referral_link.sql":
        (&'a str, &'a str) -> (Option<String>,);
    write LinkReferee = "queries/link_referee.sql":
        (&'a str, &'a str) -> (String,);
    write QualifyReferral = "queries/qualify_referral.sql":
        (&'a str, Option<&'a str>, &'a str, i64, &'a str, i64, &'a str, i64, &'a str) -> (i64,);
    write LinkMirror = "queries/link_mirror.sql":
        (&'a str, &'a str, i64, &'a str, &'a str) -> (i64,);
    write DueReferrals = "queries/due_referrals.sql":
        (i64, i64) -> (String, String, String);
    write RefuseReferral = "queries/refuse_referral.sql":
        (&'a str, &'a str) -> (bool,);
    write RewardReferral = "queries/reward_referral.sql":
        (&'a str, &'a str, &'a str, i64) -> (String,);
    write CloseReferrals = "queries/close_referrals.sql":
        (i64,) -> (String, String, String, String);
    write AddKey = "queries/add_key.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String,);
    write EndKey = "queries/end_key.sql":
        (&'a str, &'a str, &'a str) -> ();
    read KeysOf = "queries/keys_of.sql":
        (&'a str, &'a str) -> (String,);
    read PublicKey = "queries/public_key.sql":
        (&'a str,) -> (Option<String>,);
    write TakeCall = "queries/take_call.sql":
        (&'a str, &'a str, &'a str, i64) -> (Option<String>,);
    read ClosureObligations = "queries/closure_obligations.sql":
        (&'a str,) -> (Option<String>, String);
    write ForfeitPoints = "queries/forfeit_points.sql":
        (&'a str, &'a [&'a str]) -> (i64,);
    read ActiveMandates = "queries/active_mandates.sql":
        (&'a str,) -> (String, String);
    read SharingPartners = "queries/sharing_partners.sql":
        (&'a str,) -> (String,);
    write BeginEnd = "queries/begin_end.sql":
        (&'a str, i64) -> (i64,);
    read EndsDue = "queries/ends_due.sql":
        (i64,) -> (String,);
    read PartnerMandates = "queries/partner_mandates.sql":
        (&'a str,) -> (String, String);
    read SharedPersons = "queries/shared_persons.sql":
        (&'a str,) -> (String,);
    write WindDown = "queries/wind_down.sql":
        (&'a str,) -> (String,);
    write EndKeysDue = "queries/end_keys_due.sql":
        (i64,) -> (String,);
    read AccountClosable = "queries/account_closable.sql":
        (&'a str,) -> (bool,);
    read RefundingPartner = "queries/refunding_partner.sql":
        (&'a str, &'a str) -> (String, String, Option<bool>);
    write RedemptionAnswered = "queries/redemption_answered.sql":
        (&'a str,) -> (i64,);
    write StartMarketing = "queries/start_marketing.sql":
        (i64, i64) -> (String, String, bool);
    write EndMarketing = "queries/end_marketing.sql":
        (&'a str, &'a str, &'a str) -> ();
    write RedeemPointsOf = "queries/redeem_points.sql":
        (
            &'a str,
            &'a str,
            &'a str,
            &'a str,
            i64,
            i64,
            &'a str,
            i64,
            &'a str,
            &'a str,
            Option<&'a str>,
            Option<i64>,
            Option<&'a str>,
            Option<&'a str>,
        ) -> (String, Option<String>, Option<i64>, Option<String>);
    write FinishRedemption = "queries/finish_redemption.sql":
        (&'a str, bool, &'a str) -> (String, i64);
    write ExpirePoints = "queries/expire_points.sql":
        (&'a [&'a str],) -> (i64,);
    write NoticeExpiring = "queries/notice_expiring.sql":
        (i64, i64) -> (String, i64, String);
    read PointsOf = "queries/points_of.sql":
        (&'a str, Option<i64>) -> (String,);
    read PointsTotals = "queries/points_totals.sql":
        () -> (i64, i64);
    write TryCoupon = "queries/try_coupon.sql":
        (&'a str, &'a str, &'a str, i64, &'a str, i64) -> (String, Option<i64>);
    write SettleDiscount = "queries/settle_discount.sql":
        (&'a str, &'a str) -> (i64,);
    read RunningAudience = "queries/running_audience.sql":
        (&'a str,) -> (Option<String>, Option<String>, Vec<String>);
    write ClaimNotices = "queries/claim_notices.sql":
        (&'a str, &'a [&'a str]) -> (String,);
}
