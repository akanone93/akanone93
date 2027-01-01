// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Journeys, saving, the code to the phone and levels.

use kit_contract::Assurance;
use onboarding::{
    JourneyRule, OnboardingApi, OnboardingJourneyStep, SubmitStepRequest, check_journey,
    levels_defined, op,
};

use crate::world::{MINE, PHONE, Phone, STEPS, THEIRS, World, code, refused_with, text};

fn steps(codes: &[&str]) -> Vec<OnboardingJourneyStep> {
    codes
        .iter()
        .map(|c| OnboardingJourneyStep {
            code: code(c),
            optional: false,
        })
        .collect()
}

// Verifies: ONB-001, ONB-014.
#[test]
fn only_a_journey_that_keeps_the_rules_is_taken() {
    let rule = JourneyRule {
        mandatory: vec!["phone".into(), "register".into(), "face".into()],
        simplified_omits: vec!["face".into()],
        before: vec![("terms".into(), "register".into())],
        ..JourneyRule::default()
    };
    let check = |list: &[&str]| check_journey(&rule, &steps(list));
    assert_eq!(check(&["phone", "terms", "register", "face"]), Ok(()));
    for (list, broken) in [
        (&["phone", "terms", "register"][..], "mandatory:face"),
        (
            &["phone", "register", "terms", "face"],
            "before:terms:register",
        ),
        (&["phone", "register", "face"], "before:terms:register"),
        (&["terms", "phone", "register", "face"], "first:phone"),
        (
            &["phone", "terms", "terms", "register", "face"],
            "twice:terms",
        ),
        (
            &["phone", "shoe_size", "register", "face"],
            "unknown:shoe_size",
        ),
    ] {
        let found = check(list).err().unwrap_or_default();
        assert_eq!(found, broken, "{list:?}");
    }
    let simplified = JourneyRule {
        simplified: true,
        ..rule.clone()
    };
    assert_eq!(
        check_journey(&simplified, &steps(&["phone", "terms", "register"])),
        Ok(())
    );
    let list = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    assert!(levels_defined(
        &list(&["level1", "level2"]),
        &list(&["level2"])
    ));
    assert!(!levels_defined(&list(&["level2"]), &list(&["level2"])));
    assert!(!levels_defined(&list(&["level1"]), &list(&["level2"])));
}

// Verifies: ONB-001, ONB-002.
#[tokio::test]
async fn a_journey_is_versioned_and_a_started_application_keeps_its_version() {
    let world = World::new().await;
    let kind = "ONBOARDING_KIND_NEW_CUSTOMER";
    let broken = world
        .journey("other", "level1", &["phone", "terms"], kind, None)
        .await
        .unwrap_err();
    assert!(
        format!("{broken:?}").contains("JOURNEY_INVALID"),
        "{broken:?}"
    );
    let id = world.begun(MINE, PHONE).await;
    let shorter = ["phone", "terms", "register"];
    let stale = world.journey("new", "level1", &shorter, kind, None).await;
    assert!(
        format!("{stale:?}").contains("CHANGED_MEANWHILE"),
        "{stale:?}"
    );
    world
        .journey("new", "level1", &shorter, kind, Some("1"))
        .await
        .unwrap();
    assert_eq!(world.column(id, "journey_version"), "1");
    let later = world.begun(THEIRS, "+999000000001").await;
    assert_eq!(world.column(later, "journey_version"), "2");
    // A new mandatory step of the pack is added to the open application.
    world.fake.state().pack.as_mut().unwrap().journeys[0]
        .added
        .push("address".to_owned());
    world.give_until(MINE, id, "1000000001", "").await;
    assert_eq!(world.state_of(id), "collecting");
    // Nobody can say whether the place is served, or it is not: the step stays open.
    for (places, reason) in [
        (None, "DEPENDENCY_UNAVAILABLE"),
        (Some(vec![]), "WLT-1570"),
        (Some(vec!["XX".to_owned()]), "WLT-1570"),
    ] {
        world.fake.state().places = places;
        let address = World::data("address", "");
        let done = world.submit(MINE, id, "address", address).await;
        refused_with(done, reason);
        assert_eq!(world.state_of(id), "collecting");
    }
    world.fake.state().places = Some(vec!["ZZ".to_owned()]);
    let address = World::data("address", "");
    world.submit(MINE, id, "address", address).await.unwrap();
    assert_eq!(world.state_of(id), "approved");
}

// Verifies: ONB-042.
#[tokio::test]
async fn only_a_language_with_terms_can_be_chosen_and_it_stands_with_the_acceptance() {
    let world = World::new().await;
    let kind = "ONBOARDING_KIND_NEW_CUSTOMER";
    let all = ["phone", "language", "terms", "register"];
    world
        .journey("new", "level1", &all, kind, Some("1"))
        .await
        .unwrap();
    let id = world.begun(MINE, PHONE).await;
    let language = |code: &str| {
        let value = serde_json::json!({"language": {"language": code}});
        Some(crate::world::text(&value))
    };
    refused_with(
        world.submit(MINE, id, "language", language("fr")).await,
        "INVALID_REQUEST",
    );
    let done = world.submit(MINE, id, "language", language("en")).await;
    assert_eq!(done.unwrap().next_step, Some(code("terms")));
}

// Verifies: ONB-003, ONB-004, ONB-005, ONB-010.
// Example: ONB-004/a.
#[tokio::test]
async fn another_phone_takes_over_and_nothing_done_is_asked_again() {
    let world = World::new().await;
    let start = world.start(MINE, PHONE).await.unwrap();
    assert_eq!(start.next_step, code("phone"));
    assert_eq!(world.last_code().len(), 6);
    let id = start.application_id;
    let proven = world.prove(MINE, id).await;
    let first_token = proven.application_token.unwrap();
    assert_eq!(proven.next_step, Some(code("terms")));
    let terms = World::data("terms", "");
    let done = world
        .submit(MINE, id, "terms", terms.clone())
        .await
        .unwrap();
    assert_eq!(done.next_step, Some(code("consents")));

    let again = world.start(THEIRS, PHONE).await.unwrap();
    assert_eq!(again.application_id, id);
    // Until the code is proven there, the new phone reads and changes nothing.
    let early = World::data("personal_data", "");
    refused_with(
        world.submit(THEIRS, id, "personal_data", early).await,
        "NOT_FOUND",
    );
    let resumed = world.prove(THEIRS, id).await;
    assert_eq!(resumed.next_step, Some(code("consents")));
    refused_with(
        world.submit(MINE, id, "terms", terms.clone()).await,
        "NOT_FOUND",
    );
    let same = world.submit(THEIRS, id, "terms", terms).await.unwrap();
    assert_eq!(same.next_step, Some(code("consents")));

    let device = |d: &str| kit_ids::DeviceId::parse(d).unwrap();
    let mut context = world.context();
    let old = world
        .module
        .applicant_of(&mut context, first_token.as_str(), device(MINE.device))
        .await
        .unwrap();
    assert_eq!(old, None);
    let token = resumed.application_token.unwrap();
    let new = world
        .module
        .applicant_of(&mut context, token.as_str(), device(THEIRS.device))
        .await
        .unwrap();
    assert_eq!(new, Some(id));
}

// Verifies: ONB-006.
// Example: ONB-006/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_starts_at_once_make_one_application() {
    let world = World::new().await;
    let (a, b) = tokio::join!(world.start(MINE, PHONE), world.start(THEIRS, PHONE));
    assert_eq!(a.unwrap().application_id, b.unwrap().application_id);
    assert_eq!(
        world.db.ask("SELECT count(*) FROM onboarding.application"),
        "1"
    );
}

// Verifies: ONB-007, ONB-008.
#[tokio::test]
async fn an_unfinished_application_ends_and_is_deleted() {
    let world = World::new().await;
    let id = world.begun(MINE, PHONE).await;
    world.give_until(MINE, id, "1000000001", "register").await;
    world.tamper("UPDATE onboarding.application SET expires_at = now() - interval '1 second'");
    let terms = World::data("terms", "");
    refused_with(
        world.submit(MINE, id, "terms", terms).await,
        "APPLICATION_ENDED",
    );
    assert_eq!(world.state_of(id), "expired");
    world.sweep().await;
    assert_eq!(world.column(id, "purged"), "f");
    world
        .fake
        .state()
        .pack
        .as_mut()
        .unwrap()
        .settings
        .unfinished_retention = 0;
    world.sweep().await;
    let left = "(phone, phone_hash, party_id, device, token_hash) IS NULL";
    assert_eq!(world.column(id, left), "t");
    let data = "SELECT count(*) FROM onboarding.step WHERE data IS NOT NULL";
    assert_eq!(world.db.ask(data), "0");
    assert_ne!(world.db.ask("SELECT count(*) FROM onboarding.attempt"), "0");
    let next = world.start(MINE, PHONE).await.unwrap();
    assert_ne!(next.application_id, id);
}

// Verifies: ONB-011.
// Example: ONB-011/a.
#[tokio::test]
async fn a_code_dies_after_its_last_try_and_works_only_once() {
    let world = World::new().await;
    let id = world.start(MINE, PHONE).await.unwrap().application_id;
    let right = world.last_code();
    let wrong = if right == "000000" {
        "000001"
    } else {
        "000000"
    };
    let give = |code: &str| Some(text(&serde_json::json!({"phoneCode": {"code": code}})));
    for _ in 0..5 {
        refused_with(
            world.submit(MINE, id, "phone", give(wrong)).await,
            "CODE_INVALID",
        );
    }
    refused_with(
        world.submit(MINE, id, "phone", give(&right)).await,
        "CODE_INVALID",
    );
    // A stranger who knows the number of the application learns and spoils nothing.
    refused_with(
        world.submit(THEIRS, id, "phone", give(&right)).await,
        "NOT_FOUND",
    );

    let resend = Some(text(&serde_json::json!({"phone": {"phone": PHONE}})));
    world.submit(MINE, id, "phone", resend).await.unwrap();
    let fresh = world.last_code();
    world.submit(MINE, id, "phone", give(&fresh)).await.unwrap();
    refused_with(
        world.submit(MINE, id, "phone", give(&fresh)).await,
        "CODE_INVALID",
    );

    world.start(MINE, PHONE).await.unwrap();
    let late = world.last_code();
    world.tamper("UPDATE onboarding.phone_code SET expires_at = now() - interval '1 second'");
    refused_with(
        world.submit(MINE, id, "phone", give(&late)).await,
        "CODE_INVALID",
    );
}

// Verifies: ONB-011, ONB-013.
#[tokio::test]
async fn no_code_is_sent_after_the_last_of_the_day() {
    let world = World::new().await;
    for _ in 0..5 {
        world.start(MINE, PHONE).await.unwrap();
    }
    // By another phone for the same number, and by the same phone for another number.
    refused_with(world.start(THEIRS, PHONE).await, "CODE_LIMIT");
    refused_with(world.start(MINE, "+999000000002").await, "CODE_LIMIT");
    assert_eq!(world.fake.state().codes.len(), 5);
}

// Verifies: ONB-016, ONB-017, ONB-018.
#[tokio::test]
async fn a_level_is_repeated_until_set_and_a_refused_upgrade_keeps_the_old_one() {
    use kit_contract::{DbStore, Store, Wire};
    use kit_db::Cause;
    use onboarding::{OnboardingApi, StartUpgradeRequest, op};

    let world = World::new().await;
    world.fake.state().level_down = true;
    let id = world.applied(MINE, PHONE, "1000000001").await;
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "approved");
    world.fake.state().level_down = false;
    world.sweep().await;
    assert_eq!(world.state_of(id), "completed");
    let party = world.party(id);
    assert_eq!(world.fake.state().levels[&party], "level1");

    let kind = "ONBOARDING_KIND_UPGRADE";
    world
        .journey(
            "up",
            "level2",
            &["phone", "address", "screening"],
            kind,
            None,
        )
        .await
        .unwrap();
    let signed_in = Phone {
        party: Some(party),
        level: Assurance::Al3,
        ..MINE
    };
    world.fake.state().screen = Some(onboarding::ScreenResult::Unclear { list: false });
    let request = StartUpgradeRequest::accept(serde_json::json!({"targetLevel": "level2"}));
    let request = request.unwrap();
    let admitted = world.customer::<op::StartUpgrade>(signed_in);
    let mut context = world.context();
    let started = context
        .transaction_boxed(Cause::operation("onboarding.StartUpgrade"), |tx| {
            let (module, admitted, request) = (&world.module, &admitted, request.clone());
            Box::pin(async move {
                let tx: &mut <DbStore as Store>::Transaction<'_> = tx;
                Ok::<_, kit_db::DbError>(module.start_upgrade(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
        .unwrap();
    let upgrade = started.application.id;
    assert_eq!(started.application.next_step, Some(code("address")));
    let address = World::data("address", "");
    world
        .submit(signed_in, upgrade, "address", address)
        .await
        .unwrap();
    assert_eq!(world.state_of(upgrade), "review");
    // A customer who asks for more hears that staff look at it.
    let told = "SELECT count(*) FROM onboarding.kit_outbox WHERE kind =
        'onboarding.reviewNeeded.v1' AND data::jsonb->>'partyId' = (SELECT a.party_id
            FROM onboarding.application AS a WHERE a.kind = 'upgrade')";
    assert_eq!(world.db.ask(told), "1");
    let etag = world.column(upgrade, "version");
    world
        .decide(
            upgrade,
            onboarding::OnboardingDecision::Refuse,
            crate::world::FIRST_STAFF,
            false,
            &etag,
        )
        .await
        .unwrap();
    world.sweep().await;
    assert_eq!(world.fake.state().levels[&party], "level1");
    assert_eq!(world.state_of(id), "completed");
    assert!(STEPS.contains(&"phone"));
}

// Verifies: ONB-018, ONB-021, ONB-031.
#[tokio::test]
async fn an_upgrade_takes_no_number_of_another_and_needs_the_sign_in() {
    use kit_contract::{DbStore, Store, Wire};
    use kit_db::Cause;
    use onboarding::{OnboardingApi, StartUpgradeRequest, op};

    let world = World::new().await;
    let id = world.applied(MINE, PHONE, "1000000001").await;
    world.pin_and_device(id).await;
    let party = world.party(id);
    let held = kit_ids::PartyId::parse("pty_01jv000000e00800000000000m").unwrap();
    let theirs = "2000000002";
    world.fake.state().holders.insert(theirs.to_owned(), held);
    let kind = "ONBOARDING_KIND_UPGRADE";
    let steps = ["phone", "address", "register", "screening"];
    world
        .journey("up", "level2", &steps, kind, None)
        .await
        .unwrap();
    // The register check of the first level is no longer valid, so it is asked again.
    world.tamper(
        "UPDATE onboarding.step SET valid_until = transaction_timestamp() - interval '1 second' \
         WHERE code = 'register'",
    );
    let signed_in = Phone {
        party: Some(party),
        ..MINE
    };
    let request = StartUpgradeRequest::accept(serde_json::json!({"targetLevel": "level2"}));
    let request = request.unwrap();
    let admitted = world.customer::<op::StartUpgrade>(signed_in);
    let mut context = world.context();
    let started = context
        .transaction_boxed(Cause::operation("onboarding.StartUpgrade"), |tx| {
            let (module, admitted, request) = (&world.module, &admitted, request.clone());
            Box::pin(async move {
                let tx: &mut <DbStore as Store>::Transaction<'_> = tx;
                Ok::<_, kit_db::DbError>(module.start_upgrade(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
        .unwrap();
    let upgrade = started.application.id;
    let address = World::data("address", "");
    // The same phone without the sign-in of the customer.
    let refused = world
        .submit(MINE, upgrade, "address", address.clone())
        .await;
    assert!(refused.unwrap_err().contains("NOT_FOUND"));
    world
        .submit(signed_in, upgrade, "address", address)
        .await
        .unwrap();
    let records = world.fake.state().registered.len();
    let register = World::data("register", theirs);
    world
        .submit(signed_in, upgrade, "register", register)
        .await
        .unwrap();
    assert_eq!(world.state_of(upgrade), "review");
    assert_eq!(world.fake.state().registered.len(), records);
    assert_eq!(world.fake.state().levels[&party], "level1");
}

// Verifies: ONB-004, ONB-016.
#[tokio::test]
async fn requirements_name_only_what_a_customer_still_lacks() {
    use kit_contract::Wire;
    use onboarding::{GetRequirementsRequest, OnboardingApi, op};

    let world = World::new().await;
    let id = world.applied(MINE, PHONE, "1000000001").await;
    world.pin_and_device(id).await;
    let signed_in = Phone {
        party: Some(world.party(id)),
        ..MINE
    };
    let request = GetRequirementsRequest::accept(serde_json::json!({
        "kind": "ONBOARDING_KIND_NEW_CUSTOMER",
    }))
    .unwrap();
    let admitted = world.customer::<op::GetRequirements>(signed_in);
    let mut context = world.context();
    let wanted = world
        .module
        .get_requirements(&mut context, &admitted, request)
        .await
        .unwrap();
    let asked: Vec<&str> = wanted.steps.iter().map(|s| s.code.as_str()).collect();
    assert!(
        !asked.contains(&"terms") && !asked.contains(&"register"),
        "{asked:?}"
    );
}

// Verifies: ONB-005, ARC-055.
#[tokio::test]
async fn the_application_token_is_given_once_and_no_repeat_holds_it() {
    let world = World::new().await;
    let id = world.start(MINE, PHONE).await.unwrap().application_id;
    let proof = |code: &str| SubmitStepRequest {
        application_id: id,
        step_code: crate::world::code("phone"),
        data: Some(text(&serde_json::json!({"phoneCode": {"code": code}}))),
    };
    let admitted = world.customer::<op::SubmitStep>(MINE);
    let mut context = world.context();
    let right = world.last_code();
    let first = world
        .module
        .submit_step(&mut context, &admitted, proof(&right))
        .await
        .unwrap();
    assert!(first.application_token.is_some());
    let again = world
        .module
        .submit_step(&mut context, &admitted, proof(&right))
        .await
        .unwrap();
    assert_eq!(
        (again.state, &again.etag, again.application_token),
        (first.state, &first.etag, None)
    );
    let other = world
        .module
        .submit_step(&mut context, &admitted, proof("000000"))
        .await;
    let other = format!("{:?}", other.unwrap_err());
    assert!(other.contains("KEY_REUSED"), "{other}");
}
