// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Capture for another person, and what an agent tries.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Assurance, Caller, Declared, Device, Wire};
use kit_ids::{ApplicationId, DeviceId};
use onboarding::{
    GetApplicationRequest, OnboardingApi, OnboardingStepData, StartAssistedRequest,
    StartAssistedResponse, SubmitStepRequest, op,
};

use crate::world::{
    FIRST_STAFF, MINE, OTHER_DEVICE, OUTLET, PHONE, Phone, World, code, hex, refused_with,
};

const NUMBER: &str = "3000000001";
/// The device of the agent.
const AGENT_DEVICE: &str = OTHER_DEVICE;

const AGENT: Phone = Phone {
    device: AGENT_DEVICE,
    level: Assurance::Al3,
    party: None,
};

fn agent<O: Declared>(world: &World) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Agent).unwrap().another();
    let call = ask.call().unwrap();
    let device = Device {
        id: DeviceId::parse(AGENT_DEVICE).unwrap(),
        assurance: Assurance::Al3,
    };
    let principal = call.principal().clone().on_device(device);
    let call = world.call(principal);
    Admitted::check(&call).unwrap()
}

fn assisted_request(phone: &str) -> StartAssistedRequest {
    StartAssistedRequest::accept(serde_json::json!({
        "kind": "ONBOARDING_KIND_NEW_CUSTOMER", "targetLevel": "level1", "phone": phone,
        "outletId": OUTLET,
        "place": {"latitude": "9.0", "longitude": "38.7", "accuracyMetres": 10,
            "measuredAt": "2026-03-02T09:00:00.000Z"},
    }))
    .unwrap()
}

async fn assist(world: &World, phone: &str) -> Result<StartAssistedResponse, String> {
    let admitted = agent::<op::StartAssisted>(world);
    let mut context = world.context();
    let done = world
        .module
        .start_assisted(&mut context, &admitted, assisted_request(phone))
        .await;
    done.map_err(|r| format!("{r:?}"))
}

async fn give(
    world: &World,
    id: ApplicationId,
    step: &str,
    data: Option<OnboardingStepData>,
) -> Result<String, String> {
    let request = SubmitStepRequest {
        application_id: id,
        step_code: code(step),
        data,
    };
    let admitted = agent::<op::SubmitStep>(world);
    let mut context = world.context();
    let done = world
        .module
        .submit_step(&mut context, &admitted, request)
        .await;
    done.map(|d| d.write().to_string())
        .map_err(|r| format!("{r:?}"))
}

/// Captured by the agent, the number proven on the applicant's phone.
async fn handed_over(world: &World) -> ApplicationId {
    let id = assist(world, PHONE).await.unwrap().application_id;
    let again = world.start(MINE, PHONE).await.unwrap();
    assert_eq!(again.application_id, id);
    world.prove(MINE, id).await;
    id
}

async fn completed(world: &World) -> ApplicationId {
    let id = handed_over(world).await;
    for step in ["terms", "consents"] {
        world
            .submit(MINE, id, step, World::data(step, NUMBER))
            .await
            .unwrap();
    }
    for step in ["personal_data", "register", "face"] {
        let answer = give(world, id, step, World::data(step, NUMBER))
            .await
            .unwrap();
        for personal in [NUMBER, "Typed Name", "Register Name", "1990"] {
            assert!(!answer.contains(personal), "{answer}");
        }
    }
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "completed");
    id
}

// Verifies: ONB-053, ONB-054, ONB-055, ONB-056.
#[tokio::test]
async fn the_applicant_proves_and_the_agent_sees_only_the_state() {
    let world = World::new().await;
    let id = completed(&world).await;
    let admitted = agent::<op::GetApplication>(&world);
    let request = GetApplicationRequest { application_id: id };
    let mut context = world.context();
    let shown = world
        .module
        .get_application(&mut context, &admitted, request)
        .await
        .unwrap()
        .application;
    assert!(shown.masked_phone.is_none());
    assert_eq!(shown.party_id, None);
    assert!(shown.steps.len() <= 1, "{:?}", shown.steps);
    let kept = "SELECT concat_ws(' ', outlet, assisted_by IS NOT NULL, place IS NOT NULL) \
                FROM onboarding.application";
    assert_eq!(world.db.ask(kept), format!("{OUTLET} t t"));
    let party = world.party(id);
    for _ in 0..2 {
        world
            .module
            .movement_completed(&mut context, party)
            .await
            .unwrap();
    }
    let first = "SELECT count(*) FROM onboarding.kit_outbox \
                 WHERE kind = 'onboarding.firstUsed.v1'";
    assert_eq!(world.db.ask(first), "1");
}

// Verifies: ONB-054, ONB-055. Example: ONB-054/a.
#[tokio::test]
async fn nothing_of_the_applicants_part_comes_from_the_agent() {
    let world = World::new().await;
    world.fake.state().own_numbers = vec!["+999000000001".to_owned()];
    refused_with(
        assist(&world, "+999000000001").await.map(|_| ()),
        "NOT_ALLOWED",
    );
    let id = assist(&world, PHONE).await.unwrap().application_id;
    // The agent's phone asks for the code of the applicant's number.
    refused_with(world.start(AGENT, PHONE).await, "NOT_ALLOWED");
    world.start(MINE, PHONE).await.unwrap();
    let code_data = serde_json::json!({"phoneCode": {"code": world.last_code()}});
    let code_data = crate::world::text(&code_data);
    let proven = world.submit(AGENT, id, "phone", Some(code_data)).await;
    // No code was sent to it, so there is nothing to prove with.
    refused_with(proven, "NOT_FOUND");
    let ask = serde_json::json!({"phone": {"phone": PHONE}});
    let again = world
        .submit(AGENT, id, "phone", Some(crate::world::text(&ask)))
        .await;
    refused_with(again, "NOT_ALLOWED");
    assert_eq!(world.state_of(id), "started");
    world.prove(MINE, id).await;
    for step in ["phone", "terms", "consents", "pin", "biometrics"] {
        let done = give(&world, id, step, World::data(step, NUMBER)).await;
        refused_with(done, "NOT_ALLOWED");
    }
    // The number is not taken over by a second capture.
    refused_with(assist(&world, PHONE).await.map(|_| ()), "NOT_ALLOWED");
    // Staff capture is as blind, and nobody else submits into it.
    let admitted = world.staff::<op::SubmitStep>(FIRST_STAFF, false);
    let request = SubmitStepRequest {
        application_id: id,
        step_code: code("personal_data"),
        data: World::data("personal_data", NUMBER),
    };
    let mut context = world.context();
    let done = world
        .module
        .submit_step(&mut context, &admitted, request)
        .await;
    refused_with(done.map_err(|r| format!("{r:?}")), "NOT_FOUND");
}

// Verifies: ONB-053.
#[tokio::test(flavor = "multi_thread")]
async fn the_daily_limit_holds_for_requests_at_once() {
    let world = World::new().await;
    let (a, b, c) = tokio::join!(
        assist(&world, "+999111222001"),
        assist(&world, "+999111222002"),
        assist(&world, "+999111222003"),
    );
    let all = [a, b, c];
    assert_eq!(all.iter().filter(|r| r.is_ok()).count(), 2, "{all:?}");
    let refused = all.into_iter().find_map(Result::err).unwrap();
    assert!(refused.contains("ASSISTED_LIMIT"), "{refused}");
}

// Verifies: ONB-054.
#[tokio::test]
async fn the_handover_time_ends_the_application_also_for_a_late_pin() {
    let world = World::new().await;
    let id = handed_over(&world).await;
    world.tamper(
        "SET LOCAL session_replication_role = replica; UPDATE onboarding.application \
         SET handover_until = handover_until - interval '8 days'",
    );
    let done = world
        .submit(MINE, id, "terms", World::data("terms", NUMBER))
        .await;
    refused_with(done, "APPLICATION_ENDED");
    assert_eq!(world.state_of(id), "expired");
}

// Verifies: ONB-053, ONB-054, ONB-056.
#[tokio::test]
async fn the_database_holds_who_captured() {
    let world = World::new().await;
    let id = handed_over(&world).await;
    let as_module = |change: &str| {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE onboarding_write";
        let statement = format!(
            "UPDATE onboarding.application SET {change} WHERE id = '{}'",
            hex(id)
        );
        world
            .db
            .psql("onboarding", &["BEGIN", cause, role, &statement, "COMMIT"])
            .unwrap_err()
    };
    assert!(as_module("device = assisted_device").contains("23514"));
    assert!(as_module("first_used = true").contains("23514"));
    for change in [
        "assisted_by = NULL",
        "outlet = 'agt_x'",
        "handover_until = now()",
    ] {
        let error = as_module(change);
        assert!(
            error.contains("WC003") && error.contains("does not change"),
            "{error}"
        );
    }
}
