// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Minors and organisations, and what an attacker tries.

use kit_contract::{Admitted, Assurance, Module, Principal, Wire};
use kit_ids::{ApplicationId, CellId, PartyId};
use onboarding::{
    Business, GetStandingRequest, OnboardingApi, OnboardingDecision, OnboardingDocumentKind,
    OnboardingStanding, OnboardingState, StartRequest, op,
};

use crate::world::{
    CELL, DEVICE, FIRST_STAFF, MINE, PHONE, Phone, STEPS, THEIRS, World, picture, refused_with,
    text,
};

const NUMBER: &str = "4000000001";
/// Twelve years and more, one day short of eighteen on 2026-03-02.
const ALMOST_GROWN: &str = "2008-03-03";
const GROWN: &str = "2008-03-02";

fn guardian() -> Phone {
    Phone {
        device: DEVICE,
        level: Assurance::Al3,
        party: Some(PartyId::parse(kit_contract::testing::OTHER_PERSON).unwrap()),
    }
}

async fn standing(
    world: &World,
    by: Module,
    id: ApplicationId,
) -> Result<OnboardingStanding, String> {
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::module(cell, by, by.purposes()[0]).unwrap();
    let admitted = Admitted::<op::GetStanding>::check(&world.call(principal)).unwrap();
    let request = GetStandingRequest { application_id: id };
    let mut context = world.context();
    let answer = world.module.get_standing(&mut context, &admitted, request);
    let answer = answer.await.map_err(|refusal| format!("{refusal:?}"));
    answer.map(|answer| answer.standing)
}

async fn start(
    world: &World,
    who: Phone,
    kind: &str,
    phone: Option<&str>,
) -> Result<ApplicationId, String> {
    let mut written = serde_json::json!({"kind": kind, "targetLevel": "level1"});
    if let Some(phone) = phone {
        written["phone"] = serde_json::Value::from(phone);
    }
    let request = StartRequest::accept(written).unwrap();
    let admitted = world.customer::<op::Start>(who);
    let mut context = world.context();
    let done = world.module.start(&mut context, &admitted, request).await;
    done.map(|d| d.application_id).map_err(|r| format!("{r:?}"))
}

async fn minors() -> World {
    let world = World::new().await;
    world
        .journey("minor", "level1", STEPS, "ONBOARDING_KIND_MINOR", None)
        .await
        .unwrap();
    world.fake.state().register_born = Some("2012-05-05".to_owned());
    world
}

async fn give(world: &World, who: Phone, id: ApplicationId, born: &str) -> Result<(), String> {
    for step in ["terms", "consents", "personal_data", "register", "face"] {
        let data = if step == "personal_data" {
            let person = serde_json::json!({"person": {
                "name": {"displayName": "Typed Name"}, "dateOfBirth": born}});
            Some(text(&person))
        } else {
            World::data(step, NUMBER)
        };
        world.submit(who, id, step, data).await?;
    }
    Ok(())
}

const MINOR: &str = "ONBOARDING_KIND_MINOR";

// Verifies: ONB-060, ONB-061, ONB-062.
#[tokio::test]
async fn a_minor_is_registered_by_a_guardian_and_told_on_coming_of_age() {
    let world = minors().await;
    let id = start(&world, guardian(), MINOR, Some(PHONE)).await.unwrap();
    world.prove(guardian(), id).await;
    // The minor's own phone accepts nothing for the guardian.
    let alone = world
        .submit(MINE, id, "terms", World::data("terms", NUMBER))
        .await;
    assert!(alone.is_err(), "{alone:?}");
    give(&world, guardian(), id, "2012-05-05").await.unwrap();
    // Staff prove the guardianship with a document before anything is activated.
    assert_eq!(world.state_of(id), "review");
    let etag = world.column(id, "version");
    let approve = OnboardingDecision::Approve;
    world
        .decide(id, approve, FIRST_STAFF, false, &etag)
        .await
        .unwrap();
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "completed");
    let minor = world.party(id);
    let wards = world.fake.state().wards.clone();
    assert_eq!(wards, [(guardian().party.unwrap(), minor)]);
    assert_eq!(world.column(id, "adult_on"), "2030-05-05");
    let told = |world: &World| {
        let state = world.fake.state();
        let adult = onboarding::Notice::AdultSteps;
        state.told.iter().filter(|n| **n == adult).count()
    };
    world.sweep().await;
    assert_eq!(told(&world), 0);
    world.fake.state().pack.as_mut().unwrap().today =
        kit_ids::BusinessDate::parse("2030-05-05").unwrap();
    world.sweep().await;
    world.sweep().await;
    assert_eq!(told(&world), 1);
    // The app asks for the steps of an adult until they are done.
    let signed_in = Phone {
        device: DEVICE,
        level: Assurance::Al3,
        party: Some(minor),
    };
    let admitted = world.customer::<op::GetRequirements>(signed_in);
    let request = onboarding::GetRequirementsRequest::accept(serde_json::json!({
        "kind": "ONBOARDING_KIND_NEW_CUSTOMER",
    }))
    .unwrap();
    let mut context = world.context();
    let answer = onboarding::OnboardingApi::get_requirements(
        &world.module,
        &mut context,
        &admitted,
        request,
    );
    let answer = answer.await.unwrap();
    assert_eq!(answer.reason_code.unwrap().as_str(), "adult_steps");
}

// Verifies: ONB-060, ONB-061.
#[tokio::test]
async fn age_and_guardian_are_checked_to_the_day() {
    let world = minors().await;
    // Nobody signed in is a guardian.
    let done = start(&world, MINE, MINOR, Some(PHONE)).await;
    refused_with(done, "AGE_NOT_ALLOWED");
    let id = start(&world, guardian(), MINOR, Some(PHONE)).await.unwrap();
    world.prove(guardian(), id).await;
    for born in [GROWN, "2014-03-03"] {
        refused_with(give(&world, guardian(), id, born).await, "AGE_NOT_ALLOWED");
    }
    give(&world, guardian(), id, ALMOST_GROWN).await.ok();
    // An own application one day below the age needs a guardian.
    let own = world.begun(THEIRS, "+999111222777").await;
    refused_with(
        give(&world, THEIRS, own, ALMOST_GROWN).await,
        "AGE_NOT_ALLOWED",
    );
    // A typed age that the register contradicts refuses.
    world.fake.state().register_born = Some(ALMOST_GROWN.to_owned());
    give(&world, THEIRS, own, GROWN).await.ok();
    assert_eq!(world.state_of(own), "refused");
}

// Verifies: ONB-060.
#[tokio::test]
async fn a_guardian_who_is_not_proven_for_this_minor_completes_nothing() {
    let world = minors().await;
    world.fake.state().no_guardian = true;
    let id = start(&world, guardian(), MINOR, Some(PHONE)).await.unwrap();
    world.prove(guardian(), id).await;
    give(&world, guardian(), id, "2012-05-05").await.unwrap();
    let etag = world.column(id, "version");
    let approve = OnboardingDecision::Approve;
    world
        .decide(id, approve, FIRST_STAFF, false, &etag)
        .await
        .unwrap();
    world.pin_and_device(id).await;
    world.sweep().await;
    assert_eq!(world.state_of(id), "approved");
    assert_eq!(world.fake.state().wards.len(), 0);
    assert_eq!(world.fake.state().opened, 0);
}

fn business(owners: &[&str], representatives: &[&str]) -> Business {
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
    Business {
        name: "Registered Name".to_owned(),
        owners: owned(owners),
        representatives: owned(representatives),
    }
}

/// The module of the kind learns whose it is and who owns it; no other module does, and nothing
/// of a person who has applied.
async fn only_the_module_of_the_kind_learns(
    world: &World,
    id: ApplicationId,
    people: &[ApplicationId; 2],
    representative: Phone,
) {
    let found = standing(world, Module::Business, id).await.unwrap();
    assert_eq!(found.state, OnboardingState::Completed);
    let company = found.party_id.unwrap().to_string();
    assert_eq!(company, world.column(id, "party_id"));
    assert_eq!(found.acting_party_id, representative.party);
    let party = |owner: &ApplicationId| PartyId::parse(&world.column(*owner, "party_id"));
    let mut owners: Vec<PartyId> = people.iter().map(|one| party(one).unwrap()).collect();
    owners.sort_unstable();
    assert_eq!(found.owner_ids, owners);
    for (by, of) in [
        (Module::Merchants, id),
        (Module::Agents, id),
        (Module::Business, people[0]),
    ] {
        let refused = standing(world, by, of).await;
        refused_with(refused, "NOT_FOUND");
    }
}

// Verifies: ONB-063.
#[tokio::test]
async fn an_organisation_needs_every_owner_and_a_proven_representative() {
    let world = World::new().await;
    let steps = [
        "phone",
        "organisation_data",
        "organisation_documents",
        "owners",
        "representatives",
        "terms",
        "done",
    ];
    world
        .journey("firm", "level1", &steps, "ONBOARDING_KIND_BUSINESS", None)
        .await
        .unwrap();
    // The representative has passed the checks of a person.
    let person = world.applied(MINE, PHONE, NUMBER).await;
    world.pin_and_device(person).await;
    assert_eq!(world.state_of(person), "completed");
    let representative = Phone {
        party: Some(world.party(person)),
        ..MINE
    };
    world.fake.state().business = Some(business(&[NUMBER, "4000000002"], &[NUMBER]));
    let id = start(&world, representative, "ONBOARDING_KIND_BUSINESS", None)
        .await
        .unwrap();
    let organisation = serde_json::json!({"organisation": {
        "registrationNumber": "R-1", "country": "ZZ"}});
    // A company of a place that is not served is refused before any register is asked.
    world.fake.state().places = Some(vec!["XX".to_owned()]);
    let data = Some(text(&organisation));
    let done = world
        .submit(representative, id, "organisation_data", data)
        .await;
    refused_with(done, "WLT-1570");
    world.fake.state().places = Some(vec!["ZZ".to_owned()]);
    world
        .submit(
            representative,
            id,
            "organisation_data",
            Some(text(&organisation)),
        )
        .await
        .unwrap();
    let paper = picture(
        &[0xff, 0xd8, 0xff, 9],
        OnboardingDocumentKind::OrganisationPaper,
    );
    world
        .submit(representative, id, "organisation_documents", Some(paper))
        .await
        .unwrap();
    let persons = |ids: &[ApplicationId]| {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        Some(text(
            &serde_json::json!({"relatedPersons": {"applicationIds": ids}}),
        ))
    };
    // One owner of two is not every owner.
    let done = world
        .submit(representative, id, "owners", persons(&[person]))
        .await;
    refused_with(done, "INVALID_REQUEST");
    world.fake.state().register_born = None;
    let other = world.applied(THEIRS, "+999111222888", "4000000002").await;
    world.pin_and_device(other).await;
    assert_eq!(world.state_of(other), "completed");
    // Somebody who is no representative registers nothing with the other's application.
    let done = world
        .submit(representative, id, "representatives", persons(&[other]))
        .await;
    assert!(done.is_err(), "{done:?}");
    world
        .submit(representative, id, "owners", persons(&[person, other]))
        .await
        .unwrap();
    world
        .submit(representative, id, "representatives", persons(&[person]))
        .await
        .unwrap();
    world
        .submit(representative, id, "terms", World::data("terms", NUMBER))
        .await
        .unwrap();
    // A person of the staff decides; nothing is approved without one.
    assert_eq!(world.state_of(id), "review");
    let opened = world.fake.state().opened;
    let etag = world.column(id, "version");
    world
        .decide(id, OnboardingDecision::Approve, FIRST_STAFF, false, &etag)
        .await
        .unwrap();
    world.sweep().await;
    assert_eq!(world.state_of(id), "completed");
    assert_eq!(world.fake.state().opened, opened);
    let told = "SELECT count(*) FROM onboarding.kit_outbox \
                WHERE kind = 'onboarding.completed.v1' AND data LIKE '%BUSINESS%'";
    assert_eq!(world.db.ask(told), "1");

    only_the_module_of_the_kind_learns(&world, id, &[person, other], representative).await;
}
