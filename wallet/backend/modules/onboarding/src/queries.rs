// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId};

kit_db::queries! {
    module = "onboarding", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, Digest) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, Digest, &'a [u8]) -> ();
    lock(1) LockApplication = "queries/lock_application.sql":
        (&'a [RowId]) -> (String);
    read ReadApplication = "queries/read_application.sql":
        (RowId) -> (String);
    read FindOpen = "queries/find_open.sql":
        (&'a [u8], &'a str) -> (RowId);
    read FindLinked = "queries/find_linked.sql":
        (&'a [u8]) -> (RowId, Option<String>);
    read FindToken = "queries/find_token.sql":
        (&'a [u8], &'a str) -> (RowId);
    read FindPartySetup = "queries/find_party_setup.sql":
        (&'a str) -> (RowId);
    read FindPartyOpen = "queries/find_party_open.sql":
        (&'a str, &'a str) -> (RowId);
    write AddApplication = "queries/add_application.sql":
        (RowId, &'a str, Option<&'a str>, Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a str>, Option<&'a str>, &'a str, &'a str, &'a str, i32, &'a str, i64, Option<&'a str>) -> (RowId);
    write SaveApplication = "queries/save_application.sql":
        (RowId, &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, bool, Option<&'a [u8]>, Option<&'a [u8]>, bool, bool, Option<&'a str>, Option<&'a str>, bool, bool) -> ();
    write TouchApplication = "queries/touch_application.sql":
        (RowId, i64) -> ();
    write SetReviewDue = "queries/set_review_due.sql":
        (RowId, i64) -> ();
    write PurgeApplication = "queries/purge_application.sql":
        (RowId) -> ();
    write PurgeSteps = "queries/purge_steps.sql":
        (RowId) -> ();
    write PurgeVerifications = "queries/purge_verifications.sql":
        (RowId) -> ();
    write ClaimIdentity = "queries/claim_identity.sql":
        (&'a [u8], RowId) -> (bool);
    write CopySteps = "queries/copy_steps.sql":
        (RowId, &'a str) -> ();
    read Due = "queries/due.sql":
        (i64, i64) -> (RowId);
    read ListApplications = "queries/list_applications.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, RowId, Option<i64>, i64, &'a str) -> (String);
    write KeepLevelBefore = "queries/keep_level_before.sql":
        (RowId, &'a str) -> (String);
    read HeldSteps = "queries/held_steps.sql":
        (&'a str) -> (String);
    read ListSteps = "queries/list_steps.sql":
        (RowId) -> (String, String, Option<Vec<u8>>, Option<i64>, Option<i64>, bool);
    write PutStep = "queries/put_step.sql":
        (RowId, &'a str, &'a str, Option<&'a [u8]>, i64) -> ();
    write PutCode = "queries/put_code.sql":
        (RowId, &'a str, &'a [u8], i64) -> ();
    write UseCode = "queries/use_code.sql":
        (RowId, &'a str, &'a [u8], i32) -> (String);
    write CountAttempt = "queries/count_attempt.sql":
        (&'a [u8], &'a str, &'a str, i32) -> (bool);
    write PassAttempt = "queries/pass_attempt.sql":
        (&'a [u8], &'a str, &'a str) -> ();
    write AddVerification = "queries/add_verification.sql":
        (RowId, RowId, &'a str, &'a str) -> (RowId);
    read FindVerification = "queries/find_verification.sql":
        (RowId, i64) -> (RowId, String, String, String, bool);
    read LatestVerifications = "queries/latest_verifications.sql":
        (RowId) -> (RowId, String, String, String);
    write FinishVerification = "queries/finish_verification.sql":
        (RowId, &'a str, Option<&'a str>, Option<&'a [u8]>) -> ();
    read DueVerifications = "queries/due_verifications.sql":
        (i64, i64) -> (RowId);
    write AskedVerification = "queries/asked_verification.sql":
        (RowId) -> ();
    write PutPart = "queries/put_part.sql":
        (RowId, &'a str, i32, Option<&'a str>, &'a [u8]) -> ();
    read ListParts = "queries/list_parts.sql":
        (RowId, &'a str) -> (i32, Option<String>, Vec<u8>);
    write DropParts = "queries/drop_parts.sql":
        (RowId, Option<&'a str>) -> ();
    write AddDocument = "queries/add_document.sql":
        (RowId, RowId, &'a str, &'a str, &'a str, &'a str, &'a [u8], &'a str, &'a str) -> ();
    read ListDocuments = "queries/list_documents.sql":
        (RowId) -> (RowId, String, String, String, String);
    read DueDocuments = "queries/due_documents.sql":
        (&'a str, i64) -> (RowId, String);
    write DropDocument = "queries/drop_document.sql":
        (RowId) -> ();
    write AddView = "queries/add_view.sql":
        (RowId, &'a str, &'a str) -> ();
    write AddDecision = "queries/add_decision.sql":
        (RowId, &'a str, Option<&'a str>, &'a str, &'a str) -> ();
    write AddJourney = "queries/add_journey.sql":
        (&'a str, i32, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str) -> (i32);
    read FindJourney = "queries/find_journey.sql":
        (&'a str, i32) -> (String);
    read LatestOfCode = "queries/latest_of_code.sql":
        (&'a str) -> (i32, String, String, String);
    read CurrentJourney = "queries/current_journey.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String, i32, String);
    read ListJourneys = "queries/list_journeys.sql":
        (Option<&'a str>, Option<&'a str>, &'a str, i32, i64) -> (String);
    read Moment = "queries/moment.sql":
        () -> (i64);
    write AddClosure = "queries/add_closure.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, &'a str, Option<&'a str>, i64) -> (RowId);
    read ReadClosure = "queries/read_closure.sql":
        (RowId) -> (String);
    lock(2) LockClosure = "queries/lock_closure.sql":
        (&'a [RowId]) -> (String);
    read ListClosures = "queries/list_closures.sql":
        (Option<&'a str>, Option<&'a str>, RowId, Option<i64>, i64) -> (String);
    write SaveClosure = "queries/save_closure.sql":
        (RowId, &'a str, bool, bool, bool, Option<i64>) -> ();
    write AskRestriction = "queries/ask_restriction.sql":
        (RowId) -> ();
    write NoteSilent = "queries/note_silent.sql":
        (RowId, &'a [String], i64) -> (Vec<String>);
    write TryClosure = "queries/try_closure.sql":
        (RowId) -> ();
    read DueClosures = "queries/due_closures.sql":
        (i64) -> (RowId);
    write AddClosureSteps = "queries/add_closure_steps.sql":
        (RowId, &'a [RowId]) -> ();
    read ListClosureSteps = "queries/list_closure_steps.sql":
        (RowId) -> (String, RowId, bool);
    write AskStep = "queries/ask_step.sql":
        (RowId, &'a str) -> ();
    write DoneStep = "queries/done_step.sql":
        (RowId, &'a str) -> ();
    write AddReview = "queries/add_review.sql":
        (RowId, &'a str, &'a str, i32) -> ();
    write RateReview = "queries/rate_review.sql":
        (&'a str, Option<&'a str>, i32) -> ();
    read DueReviews = "queries/due_reviews.sql":
        (&'a str, i32, i32, i64, i64) -> (RowId, bool, bool);
    write RemindReview = "queries/remind_review.sql":
        (RowId, &'a str, i32) -> (String);
    read ReviewParty = "queries/review_party.sql":
        (RowId) -> (String);
    write OverdueReview = "queries/overdue_review.sql":
        (RowId, Option<&'a str>, Option<&'a str>, &'a str, i32) -> ();
    write ClaimLowering = "queries/claim_lowering.sql":
        (RowId, i64) -> (String, Option<String>, Option<String>);
    write LoweringDone = "queries/lowering_done.sql":
        (RowId) -> ();
    read OpenReview = "queries/open_review.sql":
        (&'a str) -> (RowId, String, Option<String>, Option<String>, bool);
    /// Records who has approved a review.
    write AddReviewApproval = "queries/add_review_approval.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str) -> ();

    write FinishReview = "queries/finish_review.sql":
        (RowId, &'a str) -> ();
    write EndReviews = "queries/end_reviews.sql":
        (&'a str) -> ();
    read Measures = "queries/measures.sql":
        (&'a str, &'a str, Option<&'a str>, Option<&'a str>) -> (String);
    write SetCaptured = "queries/set_captured.sql":
        (RowId, &'a str, Option<&'a str>, &'a [u8], Option<&'a str>, i64) -> (i64);
    write SetLinked = "queries/set_linked.sql":
        (RowId, &'a [u8], &'a [u8]) -> ();
    read CapturedOn = "queries/captured_on.sql":
        (&'a str, &'a str, Option<&'a str>) -> (RowId);
    write FirstUse = "queries/first_use.sql":
        (&'a str) -> (RowId, String);
    write SetAdultOn = "queries/set_adult_on.sql":
        (RowId, &'a str, i32) -> ();
    write Grown = "queries/grown.sql":
        (&'a str, i64) -> (String);
    /// A customer who came of age and has not done the steps of an adult.
    read AdultStepsDue = "queries/adult_steps_due.sql": (&'a str, &'a str) -> (RowId,);

    read StillMinor = "queries/still_minor.sql":
        (&'a str, &'a str) -> (RowId);
    read ProvenPersons = "queries/proven_persons.sql":
        (&'a [RowId]) -> (String, String);
}
