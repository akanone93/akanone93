// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{RowId, queries};

queries! {
    module = "lending", list = ALL;
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str) -> ();
    read Used = "queries/used.sql": (&'a str, &'a str, &'a str) -> (i64, i64);
    write Reserve = "queries/reserve.sql": (&'a str, &'a str, &'a str, &'a str, i64, i64, i64, i64) -> (Option<i64>, i64);
    write Release = "queries/release.sql": (&'a str,) -> (bool,);
    write LockBorrower = "queries/lock_borrower.sql": (&'a str,) -> (bool,);
    read ReadApplication = "queries/read_application.sql": (&'a str,) -> (String, bool);
    read ListApplicationsOf = "queries/list_applications.sql": (&'a str, &'a str, &'a str, &'a str, i64) -> (String, bool);
    read OpenApplication = "queries/open_application.sql": (&'a str, &'a str) -> (String,);
    write InsertApplication = "queries/insert_application.sql": (&'a str,) -> ();
    write SaveApplication = "queries/save_application.sql": (&'a str,) -> ();
    write ExpireLapsed = "queries/expire_lapsed.sql": (&'a str, &'a str) -> (bool,);
    write SweepExpired = "queries/sweep_expired.sql": (i64,) -> (bool,);
    write InsertNotice = "queries/insert_notice.sql": (&'a str, i32, &'a str) -> ();
    read OpenNotices = "queries/open_notices.sql": (&'a str, i64) -> (String, i32, String, String);
    write NoticeSent = "queries/notice_sent.sql": (&'a str, i32) -> ();
    write InsertDecision = "queries/insert_decision.sql": (&'a str,) -> ();
    read ReadDecision = "queries/read_decision.sql": (&'a str,) -> (String, String);
    write InsertOffer = "queries/insert_offer.sql": (&'a str,) -> ();
    read ReadOffer = "queries/read_offer.sql": (&'a str,) -> (String, bool);
    read ToDecide = "queries/to_decide.sql": (i64,) -> (String,);
    read ReviewOf = "queries/review_of.sql": (&'a str, i32) -> (bool, bool);
    write InsertReview = "queries/insert_review.sql": (&'a str, &'a str) -> ();
    read OwnLoad = "queries/own_load.sql": (&'a str, &'a str) -> (i64,);
    write MarkOpened = "queries/open_offer.sql": (&'a str, i32) -> ();
    write AcceptOffer = "queries/accept_offer.sql": (&'a str, i32) -> ();
    write VoidOffer = "queries/void_offer.sql": (&'a str, i32) -> ();
    write ExpireOffers = "queries/expire_offers.sql": (&'a str, i64) -> (bool,);
    write InsertLoan = "queries/insert_loan.sql": (&'a str, &'a str, i64) -> ();
    read LoanOf = "queries/loan_of.sql": (&'a str,) -> (String,);
    read UnsentContracts = "queries/unsent_contracts.sql": (i64,) -> (String, String, String);
    write ContractSent = "queries/contract_sent.sql": (&'a str,) -> ();
    read ReadLoan = "queries/read_loan.sql": (&'a str,) -> (String,);
    read WaitingPayouts = "queries/waiting_payouts.sql": (i64,) -> (String,);
    write StartPayout = "queries/start_payout.sql": (&'a str,) -> ();
    write Activate = "queries/activate.sql": (&'a str, &'a str, &'a str, &'a str) -> ();
    write PayoutFailed = "queries/payout_failed.sql": (&'a str, &'a str) -> ();
}
