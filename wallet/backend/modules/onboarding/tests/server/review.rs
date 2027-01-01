// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Identity checks, duplicates, screening, review and activation; and what an attacker tries.

use kit_contract::{Assurance, Wire};
use kit_db::Cause;
use onboarding::{
    CheckAnswer, Notice, OnboardingApi, OnboardingDecision, OnboardingDocumentKind,
    OpenImageRequest, ScreenResult, op,
};

use crate::world::{
    FIRST_STAFF, MINE, OTHER_STAFF, PHONE, Phone, SECOND_STAFF, THEIRS, World, code, hex, picture,
    refused_with, selfie, text,
};

const NUMBER: &str = "1000000001";

// Verifies: ONB-040, ONB-041, ONB-042, ONB-020, ONB-021, ONB-017.
// Example: ONB-041/a.
#[tokio::test]
async fn activation_goes_on_after_a_stop_and_opens_one_wallet() {
    let world = World::new().await;
    world.fake.state().wallet_silent = true;
    let id = world.applied(MINE, PHONE, NUMBER).await;
    assert_eq!(world.state_of(id), "approved");
    assert_eq!(world.fake.state().opened, 0);
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "approved");
    // The level is set already; the repeat still knows the level before it.
    world.sweep().await;
    let before = "SELECT level_before FROM onboarding.application";
    assert_eq!(world.db.ask(before), "level0");
    world.fake.state().wallet_silent = false;
    world.sweep().await;
    world.sweep().await;
    assert_eq!(world.state_of(id), "completed");
    {
        let state = world.fake.state();
        assert_eq!(state.opened, 1);
        assert_eq!(state.registered[0].name, "Register Name");
        assert!(state.consents.contains(&("t1".to_owned(), true)));
        assert!(state.consents.contains(&("statistics".to_owned(), false)));
        assert!(state.consents.iter().all(|c| c.0 != "marketing"));
        assert!(state.notices.contains(&Notice::Completed));
    }
    let told = "SELECT count(*) FROM onboarding.kit_outbox \
                WHERE data::jsonb @> '{\"oldLevel\": \"level0\", \"newLevel\": \"level1\"}'";
    assert_eq!(world.db.ask(told), "1");
    // Typed and register name differ: kept sealed for staff, one verification per call.
    let noted = "SELECT count(*) FROM onboarding.verification WHERE differences IS NOT NULL";
    assert_eq!(world.db.ask(noted), "1");
    let stored = "SELECT string_agg(kind || ':' || result, ',' ORDER BY kind) \
                  FROM onboarding.verification";
    assert_eq!(world.db.ask(stored), "face:passed,register:passed");
}

// Verifies: ONB-031, ONB-032.
// Example: ONB-031/a.
#[tokio::test]
async fn an_identity_that_has_a_relationship_is_refused_without_a_word_about_it() {
    let world = World::new().await;
    let held = kit_ids::PartyId::parse("pty_01jv000000e00800000000000m").unwrap();
    world.fake.state().holders.insert(NUMBER.to_owned(), held);
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "face").await;
    // Nothing is said before the proof is complete.
    assert_eq!(world.state_of(id), "collecting");
    let refused = world.submit(MINE, id, "face", Some(selfie())).await;
    let refused = refused.unwrap_err();
    assert!(refused.contains("SIGN_IN_INSTEAD"), "{refused}");
    assert!(!refused.contains(NUMBER) && !refused.contains("pty_"));
    assert_eq!(world.state_of(id), "refused");
    // The applicant is told, and never the person who has the identity number.
    let told = world.db.ask(
        "SELECT string_agg(data::jsonb->>'partyId', ' ') FROM onboarding.kit_outbox
         WHERE kind = 'onboarding.refused.v1'",
    );
    let own = "SELECT party_id FROM onboarding.application";
    assert_eq!(told, world.db.ask(own));
    assert_ne!(told, held.to_string());
    assert_eq!(world.fake.state().screened, 0);
}

// Verifies: ONB-032.
#[tokio::test(flavor = "multi_thread")]
async fn one_identity_is_approved_only_once() {
    let world = World::new().await;
    let first = world.begun(MINE, PHONE).await;
    let second = world.begun(THEIRS, "+999000000003").await;
    world.give_until(MINE, first, NUMBER, "face").await;
    world.give_until(THEIRS, second, NUMBER, "face").await;
    let (a, b) = tokio::join!(
        world.submit(MINE, first, "face", Some(selfie())),
        world.submit(THEIRS, second, "face", Some(selfie())),
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    let approved = "SELECT count(*) FROM onboarding.application WHERE state = 'approved'";
    assert_eq!(world.db.ask(approved), "1");
}

// Verifies: ONB-033, ONB-040.
#[tokio::test]
async fn without_an_answer_of_the_screening_nobody_is_approved() {
    let world = World::new().await;
    world.fake.state().screen = Some(ScreenResult::Unavailable);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    world.pin_and_device(id).await;
    world.sweep().await;
    assert_eq!(world.state_of(id), "checking");
    assert_eq!(world.fake.state().opened, 0);
    world.fake.state().screen = None;
    world.sweep().await;
    assert_eq!(world.state_of(id), "completed");
}

// Verifies: ONB-034, ONB-035, ONB-037, ONB-038.
// Example: ONB-038/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_case_in_review_is_decided_once_by_people_without_a_tie_to_it() {
    let world = World::new().await;
    world.fake.state().screen = Some(ScreenResult::Unclear { list: true });
    let id = world.applied(MINE, PHONE, NUMBER).await;
    assert_eq!(world.state_of(id), "review");
    assert_eq!(world.fake.state().queued.len(), 1);
    // The deadline passes: staff are alerted, a new time is told, nothing is approved.
    world.tamper("UPDATE onboarding.application SET review_due_at = now() - interval '1 hour'");
    world.sweep().await;
    assert_eq!(world.fake.state().overdue, 1);
    assert_eq!(world.fake.state().queued.len(), 2);
    assert_eq!(world.state_of(id), "review");

    let approve = OnboardingDecision::Approve;
    let etag = world.column(id, "version");
    let alone = world.decide(id, approve, FIRST_STAFF, false, &etag).await;
    refused_with(alone, "APPROVAL_REQUIRED");
    // The first person or the second is a relative of the applicant.
    for tied in [FIRST_STAFF, SECOND_STAFF] {
        world.fake.state().relative = vec![kit_ids::StaffId::parse(tied).unwrap()];
        let decided = world.decide(id, approve, FIRST_STAFF, true, &etag).await;
        refused_with(decided, "DECISION_NOT_ALLOWED");
    }
    world.fake.state().relative.clear();
    let refuse = OnboardingDecision::Refuse;
    let (a, b) = tokio::join!(
        world.decide(id, refuse, FIRST_STAFF, true, &etag),
        world.decide(id, approve, OTHER_STAFF, true, &etag),
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    let lost = a.err().or(b.err()).unwrap();
    assert!(lost.contains("CHANGED_MEANWHILE"), "{lost}");
    assert_eq!(
        world.db.ask("SELECT count(*) FROM onboarding.decision"),
        "1"
    );
}

// Verifies: ONB-035, ONB-037.
#[tokio::test]
async fn a_refusal_after_review_gives_no_reason() {
    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("face", CheckAnswer::Unclear);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    assert_eq!(world.state_of(id), "review");
    let etag = world.column(id, "version");
    let done = world
        .decide(id, OnboardingDecision::Refuse, FIRST_STAFF, false, &etag)
        .await
        .unwrap();
    assert!(done.application.reason_code.is_some());
    let admitted = world.customer::<op::GetApplication>(Phone {
        party: Some(world.party(id)),
        ..MINE
    });
    let request = onboarding::GetApplicationRequest { application_id: id };
    let mut context = world.context();
    let seen = world
        .module
        .get_application(&mut context, &admitted, request)
        .await
        .unwrap();
    assert_eq!(seen.application.reason_code, None);
    let terms = World::data("terms", "");
    refused_with(
        world.submit(MINE, id, "terms", terms).await,
        "APPLICATION_REFUSED",
    );
}

// Verifies: ONB-022, ONB-023.
// Example: ONB-023/a.
#[tokio::test]
async fn three_failed_checks_end_the_checks_of_the_day() {
    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("register", CheckAnswer::Failed { unreadable: false });
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    for _ in 0..3 {
        let data = World::data("register", NUMBER);
        let failed = world.submit(MINE, id, "register", data).await.unwrap();
        let shown = format!("{:?}", failed.write().to_string());
        assert!(shown.contains("STATUS_FAILED"), "{shown}");
    }
    let data = World::data("register", NUMBER);
    refused_with(
        world.submit(MINE, id, "register", data).await,
        "CHECK_LIMIT",
    );
    assert_eq!(world.fake.state().calls.len(), 3);
}

// Verifies: ONB-024, ONB-025, ONB-030.
// Example: ONB-025/a.
#[tokio::test]
async fn a_picture_is_taken_only_from_a_trusted_phone_and_only_if_it_is_one() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "face").await;
    let weak = Phone {
        level: Assurance::Al1,
        ..MINE
    };
    refused_with(
        world.submit(weak, id, "face", Some(selfie())).await,
        "REMOTE_CHECK_NOT_POSSIBLE",
    );
    world.fake.state().certified = false;
    refused_with(
        world.submit(MINE, id, "face", Some(selfie())).await,
        "CHECK_NOT_AVAILABLE",
    );
    world.fake.state().certified = true;
    let selfie_kind = OnboardingDocumentKind::Selfie;
    let not_a_picture = picture(b"MZ program", selfie_kind);
    let too_large = picture(
        &[0xff, 0xd8, 0xff].repeat(40_000 / 3),
        OnboardingDocumentKind::IdentityFront,
    );
    let wrong_sum = text(&serde_json::json!({"file": {
        "position": 0, "content": "/9j/4AECAwQ=", "kind": selfie_kind.write(),
        "mediaType": "ONBOARDING_MEDIA_TYPE_JPEG", "size": "8", "sha256": "0".repeat(64),
    }}));
    let no_head = text(&serde_json::json!({"file": {"position": 3, "content": "AAAA"}}));
    for bad in [not_a_picture, too_large, wrong_sum, no_head] {
        refused_with(
            world.submit(MINE, id, "face", Some(bad)).await,
            "IMAGE_NOT_USABLE",
        );
    }
    assert!(world.fake.state().calls.iter().all(|c| *c != "face"));
    world
        .submit(MINE, id, "face", Some(selfie()))
        .await
        .unwrap();
    assert_eq!(world.state_of(id), "approved");
}

// Verifies: ONB-028, ONB-029.
// Example: ONB-028/a.
#[tokio::test]
async fn a_missing_answer_waits_and_a_repeated_answer_changes_nothing() {
    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("register", CheckAnswer::Unavailable);
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    let data = World::data("register", NUMBER);
    let waiting = world.submit(MINE, id, "register", data).await.unwrap();
    assert_eq!(waiting.step_status.code(), "waiting");
    world.sweep().await;
    assert_eq!(world.fake.state().calls.len(), 1);
    world.tamper("UPDATE onboarding.verification SET asked_at = now() - interval '6 minutes'");
    world.fake.state().answers.clear();
    world.sweep().await;
    assert!(world.fake.state().notices.contains(&Notice::Continue));
    let row = world
        .db
        .ask("SELECT replace(id::text, '-', '') FROM onboarding.verification");
    let bytes = u128::from_str_radix(&row, 16).unwrap().to_be_bytes();
    let verification = kit_ids::VerificationId::from_bytes(bytes).unwrap();
    let mut context = world.context();
    for _ in 0..2 {
        world
            .module
            .record_result(
                &mut context,
                verification,
                CheckAnswer::Failed { unreadable: false },
            )
            .await
            .unwrap();
    }
    let result = "SELECT result FROM onboarding.verification";
    assert_eq!(world.db.ask(result), "passed");
    world
        .submit(MINE, id, "face", Some(selfie()))
        .await
        .unwrap();
    assert_eq!(world.state_of(id), "approved");
}

// Verifies: ONB-003.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_step_twice_at_once_asks_the_connector_once() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    let (a, b) = tokio::join!(
        world.submit(MINE, id, "register", World::data("register", NUMBER)),
        world.submit(MINE, id, "register", World::data("register", NUMBER)),
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(world.fake.state().calls, ["register"]);
}

// Verifies: ONB-026, ONB-027.
#[tokio::test]
async fn a_picture_is_sealed_shown_only_with_a_record_and_deleted_on_its_day() {
    let world = World::new().await;
    let id = world.applied(MINE, PHONE, NUMBER).await;
    let sealed = world.fake.state().objects.values().next().unwrap().clone();
    assert!(!sealed.windows(3).any(|w| w == [0xff, 0xd8, 0xff]));
    let document = world.db.ask("SELECT id FROM onboarding.document");
    let request = OpenImageRequest::accept(serde_json::json!({
        "applicationId": id.to_string(), "documentId": document, "position": 0,
        "reasonCode": "review",
    }))
    .unwrap();
    let admitted = world.staff::<op::OpenImage>(FIRST_STAFF, false);
    let mut context = world.context();
    let shown = context
        .transaction_boxed(Cause::operation("onboarding.OpenImage"), |tx| {
            let (module, admitted, request) = (&world.module, &admitted, request.clone());
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(module.open_image(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
        .unwrap();
    assert!(shown.part.size.unwrap() > 8, "marked with the viewer");
    let views = "SELECT staff || ' ' || reason FROM onboarding.image_view";
    assert_eq!(world.db.ask(views), format!("{FIRST_STAFF} review"));
    // The key keeps no image: the same request shows and records again, another is refused.
    let mut other = request.clone();
    other.reason_code = crate::world::code("complaint");
    assert!(open_image(&world, &admitted, request.clone()).await.is_ok());
    let refused = open_image(&world, &admitted, other).await.unwrap_err();
    assert!(refused.contains("KEY_REUSED"), "{refused}");
    assert_eq!(
        world.db.ask("SELECT count(*) FROM onboarding.image_view"),
        "2"
    );
    let kept = "SELECT max(length(answer)) FROM onboarding.answer \
                WHERE operation = 'OpenImage'";
    assert_eq!(world.db.ask(kept), "0");
    // Nobody looks at the images of an application that is over.
    world.tamper(
        "SET LOCAL session_replication_role = replica; \
         UPDATE onboarding.application SET state = 'refused'",
    );
    let admitted = world.staff::<op::OpenImage>(FIRST_STAFF, false);
    let refused = open_image(&world, &admitted, request).await.unwrap_err();
    assert!(refused.contains("APPLICATION_ENDED"), "{refused}");
    world.fake.state().pack.as_mut().unwrap().today =
        kit_ids::BusinessDate::parse("2027-01-01").unwrap();
    world.sweep().await;
    assert!(world.fake.state().objects.is_empty());
    assert_eq!(world.db.ask("SELECT deleted FROM onboarding.document"), "t");
}

// Verifies: ONB-005.
#[tokio::test]
async fn another_person_goes_on_with_nothing() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    let stranger = Phone {
        party: Some(kit_ids::PartyId::parse("pty_01jv000000e00800000000000g").unwrap()),
        ..MINE
    };
    let terms = World::data("terms", "");
    refused_with(
        world.submit(THEIRS, id, "terms", terms.clone()).await,
        "NOT_FOUND",
    );
    world
        .submit(MINE, id, "terms", terms.clone())
        .await
        .unwrap();
    let data = World::data("personal_data", "");
    world.submit(MINE, id, "personal_data", data).await.unwrap();
    // A signed-in stranger on the same phone, once the application has a person.
    refused_with(
        world.submit(stranger, id, "terms", terms).await,
        "NOT_FOUND",
    );
}

// Verifies: ONB-032, ONB-033, ONB-038.
#[tokio::test]
async fn the_database_refuses_what_the_module_must_not_do() {
    let world = World::new().await;
    world.fake.state().screen = Some(ScreenResult::Unavailable);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    let as_module = |statement: &str| {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE onboarding_write";
        world
            .db
            .psql("onboarding", &["BEGIN", cause, role, statement, "COMMIT"])
            .unwrap_err()
    };
    let by_id = format!("WHERE id = '{}'", hex(id));
    let approve = format!("UPDATE onboarding.application SET state = 'approved' {by_id}");
    assert!(as_module(&approve).contains("screened"));
    let back = format!("UPDATE onboarding.application SET state = 'started' {by_id}");
    assert!(as_module(&back).contains("not drawn"));
    assert!(as_module("UPDATE onboarding.attempt SET count = 0").contains("only grows"));
    let fresh = "UPDATE onboarding.phone_code SET tries = 0, used = false";
    assert!(as_module(fresh).contains("not renewed"));
    let undo = "UPDATE onboarding.verification SET result = 'failed'";
    assert!(as_module(undo).contains("is final"));
    assert!(as_module("DELETE FROM onboarding.decision").contains("denied"));
}

// Verifies: ONB-031, ONB-032.
#[tokio::test]
async fn before_the_proof_has_passed_a_number_tells_nothing() {
    let world = World::new().await;
    let held = kit_ids::PartyId::parse("pty_01jv000000e00800000000000m").unwrap();
    world.fake.state().holders.insert(NUMBER.to_owned(), held);
    world
        .fake
        .state()
        .answers
        .insert("face", CheckAnswer::Unclear);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    assert_eq!(world.state_of(id), "review");
    let etag = world.column(id, "version");
    let done = world
        .decide(id, OnboardingDecision::Approve, FIRST_STAFF, false, &etag)
        .await
        .unwrap();
    assert_eq!(done.application.state.code(), "refused");
    assert_eq!(world.fake.state().opened, 0);
}

// Verifies: ONB-035.
#[tokio::test]
async fn who_only_signs_as_second_person_decides_nothing() {
    use kit_contract::testing::Ask;
    use kit_contract::{Admitted, Approval, Caller, Declared};

    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("face", CheckAnswer::Unclear);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    let call = Ask::new(op::DecideApplication::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission, Approval::Reason])
        .holding("wallet.onboarding.approve")
        .call()
        .unwrap();
    let admitted = Admitted::<op::DecideApplication>::check(&call).unwrap();
    let request = onboarding::DecideApplicationRequest::accept(serde_json::json!({
        "applicationId": id.to_string(), "decision": "ONBOARDING_DECISION_APPROVE",
        "reasonCode": "checked", "etag": world.column(id, "version"),
    }))
    .unwrap();
    let mut context = world.context();
    let refused = context
        .transaction_boxed(Cause::operation("onboarding.DecideApplication"), |tx| {
            let (module, admitted, request) = (&world.module, &admitted, request.clone());
            Box::pin(async move {
                let done = module.decide_application(tx, admitted, request).await;
                Ok::<_, kit_db::DbError>(done.map_err(|refused| format!("{refused:?}")))
            })
        })
        .await
        .unwrap();
    refused_with(refused, "NOT_ALLOWED");
}

// Verifies: ONB-011.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_used_twice_at_once_works_once() {
    let world = World::new().await;
    let id = world.start(MINE, PHONE).await.unwrap().application_id;
    let code = world.last_code();
    let give = || Some(text(&serde_json::json!({"phoneCode": {"code": code}})));
    let (a, b) = tokio::join!(
        world.submit(MINE, id, "phone", give()),
        world.submit(MINE, id, "phone", give()),
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
}

// Verifies: ONB-013.
#[tokio::test]
async fn asking_for_a_code_again_tells_nothing_of_the_application() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    let again = || Some(text(&serde_json::json!({"phone": {"phone": PHONE}})));
    let theirs = world.submit(THEIRS, id, "phone", again()).await.unwrap();
    assert_eq!(theirs.next_step, Some(code("phone")));
    assert_eq!(theirs.state.code(), "started");
    assert_eq!(theirs.etag.as_str(), "1");
}

// Verifies: ONB-034.
#[tokio::test]
async fn the_database_ends_a_review_only_with_a_person() {
    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("face", CheckAnswer::Unclear);
    let id = world.applied(MINE, PHONE, NUMBER).await;
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for change in [
        "state = 'approved'",
        "state = 'refused'",
        "two_person = NOT two_person",
    ] {
        let statement = format!(
            "UPDATE onboarding.application SET {change} WHERE id = '{}'",
            hex(id)
        );
        let role = "SET LOCAL ROLE onboarding_write";
        let error = world
            .db
            .psql("onboarding", &["BEGIN", cause, role, &statement, "COMMIT"])
            .unwrap_err();
        assert!(error.contains("ended by a person"), "{error}");
    }
}

// Verifies: ONB-025.
#[tokio::test]
async fn a_weak_phone_asks_no_register() {
    let world = World::new().await;
    let weak = Phone {
        level: Assurance::Al1,
        ..MINE
    };
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    let data = World::data("register", NUMBER);
    refused_with(
        world.submit(weak, id, "register", data).await,
        "REMOTE_CHECK_NOT_POSSIBLE",
    );
    assert_eq!(world.fake.state().calls.len(), 0);
}

// Verifies: ONB-030.
#[tokio::test]
async fn parts_beyond_the_size_that_was_named_are_not_kept() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "face").await;
    let first = text(&serde_json::json!({"file": {
        "position": 0, "content": "/9j/4A==", "kind": OnboardingDocumentKind::Selfie.write(),
        "mediaType": "ONBOARDING_MEDIA_TYPE_JPEG", "size": "5", "sha256": "0".repeat(64),
    }}));
    world.submit(MINE, id, "face", Some(first)).await.unwrap();
    let gap = text(&serde_json::json!({"file": {"position": 5, "content": "AAAA"}}));
    refused_with(
        world.submit(MINE, id, "face", Some(gap)).await,
        "IMAGE_NOT_USABLE",
    );
    let kept = "SELECT count(*) FROM onboarding.upload_part WHERE content IS NOT NULL";
    assert_eq!(world.db.ask(kept), "0");
}

// Verifies: ONB-028.
#[tokio::test]
async fn nobody_is_asked_about_an_application_that_has_ended() {
    let world = World::new().await;
    world
        .fake
        .state()
        .answers
        .insert("register", CheckAnswer::Unavailable);
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    let data = World::data("register", NUMBER);
    world.submit(MINE, id, "register", data).await.unwrap();
    world.tamper(&format!(
        "UPDATE onboarding.application SET state = 'abandoned' WHERE id = '{}'",
        hex(id)
    ));
    world.tamper("UPDATE onboarding.verification SET asked_at = asked_at - interval '1 day'");
    let before = world.fake.state().calls.len();
    world.sweep().await;
    assert_eq!(world.fake.state().calls.len(), before);
}

async fn open_image(
    world: &World,
    admitted: &kit_contract::Admitted<op::OpenImage>,
    request: OpenImageRequest,
) -> Result<(), String> {
    let mut context = world.context();
    context
        .transaction_boxed(Cause::operation("onboarding.OpenImage"), |tx| {
            let request = request.clone();
            Box::pin(async move {
                let done = world.module.open_image(tx, admitted, request).await;
                done.map(|_| ())
                    .map_err(|refused| crate::world::Stop::Refused(format!("{refused:?}")))
            })
        })
        .await
        .map_err(|stop| format!("{stop:?}"))
}

// Verifies: CNS-001 (F), ONB-042 (S, E).
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_looked_up_before_the_acceptance_of_the_terms_is_recorded() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, NUMBER, "register").await;
    assert_eq!(world.fake.state().consents.len(), 0);
    world.fake.state().consent_silent = true;
    let data = || World::data("register", NUMBER);
    let refused = world.submit(MINE, id, "register", data()).await;
    refused_with(refused, "DEPENDENCY_UNAVAILABLE");
    assert!(!world.fake.state().calls.contains(&"register"));
    let begun = "SELECT count(*) FROM onboarding.verification";
    assert_eq!(world.db.ask(begun), "0");

    world.fake.state().consent_silent = false;
    world.submit(MINE, id, "register", data()).await.unwrap();
    let state = world.fake.state();
    assert_eq!(state.consents, [("t1".to_owned(), true)]);
    assert!(state.calls.contains(&"register"));
}

// Verifies: IDN-024 (S), CNS-004 (E), CNS-005 (E).
#[tokio::test(flavor = "multi_thread")]
async fn without_the_consent_of_its_person_no_face_is_kept_or_checked() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    let give = |json: serde_json::Value| world.submit(MINE, id, "consents", Some(text(&json)));
    world.give_until(MINE, id, NUMBER, "consents").await;
    // A consent names the version that was shown, and only what may be asked for.
    for (purposes, versions) in [
        (&["biometric_check"][..], &[][..]),
        (&["biometric_check"], &["1"]),
        (&["location"], &["2"]),
    ] {
        let wrong = serde_json::json!({"consents": {
            "purposes": purposes, "textVersions": versions}});
        refused_with(give(wrong).await, "INVALID_REQUEST");
    }
    // Nothing ticked is an answer too, and registration goes on.
    give(serde_json::json!({"consents": {"purposes": [], "textVersions": []}}))
        .await
        .unwrap();
    for step in ["personal_data", "register"] {
        let data = World::data(step, NUMBER);
        world.submit(MINE, id, step, data).await.unwrap();
    }
    let refused = world.submit(MINE, id, "face", Some(selfie())).await;
    refused_with(refused, "REMOTE_CHECK_NOT_POSSIBLE");
    let kept = "SELECT count(*) FROM onboarding.document";
    assert_eq!(world.db.ask(kept), "0");
    assert!(!world.fake.state().calls.contains(&"face"));
    // Silence is no yes.
    world.fake.state().consent_silent = true;
    let refused = world.submit(MINE, id, "face", Some(selfie())).await;
    refused_with(refused, "DEPENDENCY_UNAVAILABLE");
    world.fake.state().consent_silent = false;
    // Who consents later, by an own action at `consent`, goes on.
    world.fake.state().agreed_before = true;
    world
        .submit(MINE, id, "face", Some(selfie()))
        .await
        .unwrap();
    assert_eq!(world.db.ask(kept), "1");
}
