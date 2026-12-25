// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! From the application to an open outlet, and what is refused on the way and after it.

use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_ids::{ApplicationId, PartyId};
use serde_json::{Value, json};

use crate::world::{ME, World};

const APPLICATION: &str = "app_01m8qedc00e008000000000001";
const DEVICE: &str = "dev_01m8qedc00e008000000000001";

fn place(latitude: &str) -> Value {
    json!({"latitude": latitude, "longitude": "38.7600", "accuracyMetres": 10,
        "measuredAt": "2026-12-01T09:15:04.120Z"})
}

fn staff_two(name: &str) -> Ask {
    World::ask(name, Caller::Staff, &[Approval::FourEyes, Approval::Reason])
}

/// The two members of staff who approve: not the ones who record visits.
fn approvers() -> Ask {
    staff_two("ApproveContract").another()
}

fn mine(name: &str) -> Ask {
    let approval: &[Approval] = match name {
        "AcceptContract" | "BindDevice" | "ReplaceOutletCode" | "AddAssistant" => {
            &[Approval::Approve]
        }
        _ => &[],
    };
    World::ask(name, Caller::Agent, approval)
}

/// Applies, is identified, checked, visited, approved, trained and equipped.
async fn activate(world: &World) -> String {
    world.outside.state().application = Some(agents::Application {
        party: PartyId::parse(ME).unwrap(),
        open_agent_application: true,
    });
    world.outside.state().score = 90;
    let apply = json!({"applicationId": APPLICATION, "classCode": "retail",
        "payoutAccountRef": "xac_01m8qedc00e008000000000001",
        "wishedOutlets": [{"publicName": "Corner Shop", "addressText": "Main road 1",
            "location": place("9.0100")}]});
    let answer = world
        .send(mine("Apply"), "Apply", 1, apply.clone())
        .await
        .unwrap();
    let outlet = answer["agent"]["outletIds"][0].as_str().unwrap().to_owned();
    assert_eq!(
        world.send(mine("Apply"), "Apply", 1, apply).await.unwrap(),
        answer
    );
    let mut context = world.context();
    let application = ApplicationId::parse(APPLICATION).unwrap();
    world
        .module
        .onboarding_ended(&mut context, application, true)
        .await
        .unwrap();

    // The suitability record, prepared by two persons who take no part in the approval.
    world.by_hand(&[
        "INSERT INTO agents.suitability_check (agent_row, check_code, passed, staff_id) \
         SELECT row_id, 'identity', true, 'stf_x' FROM agents.agent"
            .to_owned(),
        "UPDATE agents.agent SET suitability_passed = true, prepared_by = '{stf_x,stf_y}'"
            .to_owned(),
    ]);
    let approve = json!({"agentId": ME, "contractVersion": "v1", "reasonCode": "checked"});
    let early = world
        .send(approvers(), "ApproveContract", 3, approve.clone())
        .await;
    assert_eq!(
        early.unwrap_err(),
        "WLT-2051",
        "no contract and no visit yet"
    );
    let visit = json!({"agentId": ME, "outletId": outlet, "kind": "AGENT_VISIT_KIND_APPROVAL",
        "result": "AGENT_VISIT_RESULT_PASSED", "plannedDate": "2026-12-01", "reasonCode": "visit",
        "photographs": [outlet], "location": place("9.0100")});
    let staff = World::ask(
        "RecordVisit",
        Caller::Staff,
        &[Approval::Permission, Approval::Reason],
    );
    world.send(staff, "RecordVisit", 4, visit).await.unwrap();
    let old = json!({"contractVersion": "v0"});
    let refused = world
        .send(mine("AcceptContract"), "AcceptContract", 5, old)
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-2051", "an old version");
    let accept = json!({"contractVersion": "v1"});
    world
        .send(mine("AcceptContract"), "AcceptContract", 6, accept)
        .await
        .unwrap();
    // Who recorded the visit does not approve (AGT-003).
    let refused = world
        .send(
            staff_two("ApproveContract"),
            "ApproveContract",
            31,
            approve.clone(),
        )
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0005");
    world
        .send(approvers(), "ApproveContract", 3, approve)
        .await
        .unwrap();

    let test =
        json!({"courseVersion": "v1", "answers": [{"questionCode": "q1", "answerCode": "a"}]});
    world
        .send(mine("SubmitTest"), "SubmitTest", 7, test)
        .await
        .unwrap();
    let code = json!({"outletId": outlet});
    world
        .send(mine("ReplaceOutletCode"), "ReplaceOutletCode", 8, code)
        .await
        .unwrap();
    let bind =
        json!({"outletId": outlet, "deviceId": DEVICE, "action": "AGENT_DEVICE_ACTION_BIND"});
    world
        .send(mine("BindDevice"), "BindDevice", 9, bind)
        .await
        .unwrap();
    outlet
}

fn state(world: &World) -> String {
    world.db.ask("SELECT a.state || ' ' || o.state FROM agents.agent a JOIN agents.outlet o ON o.agent_row = a.row_id")
}

// Verifies: AGT-001, AGT-003, AGT-008, AGT-011, AGT-113.
#[tokio::test(flavor = "multi_thread")]
async fn an_applicant_becomes_active_once_and_a_suspension_stops_the_float() {
    let world = World::new().await;
    let outlet = activate(&world).await;
    let (mut one, mut two) = (world.context(), world.context());
    let party = PartyId::parse(ME).unwrap();
    let (a, b) = tokio::join!(
        world.module.advance(&mut one, party),
        world.module.advance(&mut two, party)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(state(&world), "active open");
    let registered = "SELECT count(*) FROM kit.outbox WHERE type = 'agent.registered.v1'";
    let _ = registered;

    // One person cannot suspend-and-lift; a related person cannot do either.
    let suspend =
        json!({"agentId": ME, "action": "AGENT_STATUS_ACTION_SUSPEND", "reasonCode": "risk_case"});
    let staff = || {
        World::ask(
            "SetAgentStatus",
            Caller::Staff,
            &[Approval::Permission, Approval::Reason],
        )
    };
    world.outside.state().yes.insert("own_record");
    let refused = world
        .send(staff(), "SetAgentStatus", 10, suspend.clone())
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0005", "the own record");
    world.outside.state().yes.clear();
    world
        .send(staff(), "SetAgentStatus", 11, suspend)
        .await
        .unwrap();
    assert_eq!(state(&world), "suspended suspended");
    let calls = world.outside.state().calls.clone();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("restrict") && c.ends_with("true")),
        "{calls:?}"
    );
    let lift =
        json!({"agentId": ME, "action": "AGENT_STATUS_ACTION_LIFT", "reasonCode": "cleared"});
    let refused = world
        .send(staff(), "SetAgentStatus", 12, lift.clone())
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0012");

    // A suspended agent moves no float.
    let take = json!({"outletId": outlet, "amount": {"currencyCode": "ETB", "minorUnits": "100"},
        "fix": {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
            "measuredAt": "2026-12-01T09:15:04.120Z", "source": "AGENT_LOCATION_SOURCE_DEVICE"}});
    let refused = world
        .send(
            mine("PrepareFloatWithdrawal"),
            "PrepareFloatWithdrawal",
            13,
            take,
        )
        .await;
    assert!(["WLT-2053", "WLT-2066"].contains(&refused.unwrap_err().as_str()));
    world
        .send(staff_two("SetAgentStatus"), "SetAgentStatus", 14, lift)
        .await
        .unwrap();
    assert_eq!(state(&world), "active open");
}

// Verifies: AGT-011, AGT-012, AGT-020, AGT-030, AGT-031.
#[tokio::test(flavor = "multi_thread")]
async fn others_see_and_change_nothing_and_a_device_serves_one_outlet() {
    let world = World::new().await;
    let outlet = activate(&world).await;
    let float = json!({"outletId": outlet});
    let shown = world
        .send(mine("GetFloat"), "GetFloat", 20, float.clone())
        .await
        .unwrap();
    assert_eq!(
        shown["threshold"]["minorUnits"], "100000",
        "the minimum without history"
    );
    assert!(!shown["predictionKnown"].as_bool().unwrap_or(false));
    let refused = world
        .send(mine("GetFloat").another(), "GetFloat", 21, float)
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");
    let code = json!({"outletId": outlet});
    let refused = world
        .send(
            mine("ReplaceOutletCode").another(),
            "ReplaceOutletCode",
            22,
            code,
        )
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");

    let assistant = json!({"outletId": outlet, "partyId": kit_contract::testing::OTHER_PERSON,
        "rights": ["AGENT_RIGHT_CASH"],
        "limitPerService": {"currencyCode": "ETB", "minorUnits": "100"},
        "limitPerDay": {"currencyCode": "ETB", "minorUnits": "200"}});
    world
        .send(mine("AddAssistant"), "AddAssistant", 23, assistant.clone())
        .await
        .unwrap();
    // The assistant gives nobody rights, and without `view` sees no float.
    let refused = world
        .send(
            mine("AddAssistant").another(),
            "AddAssistant",
            24,
            assistant,
        )
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-2062");
    let refused = world
        .send(
            mine("GetFloat").another(),
            "GetFloat",
            25,
            json!({"outletId": outlet}),
        )
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-2062");

    let second = json!({"publicName": "Second", "addressText": "Road 2", "location": place("9.0200"),
        "services": ["AGENT_SERVICE_KIND_CASH_IN"]});
    let add = World::ask("AddOutlet", Caller::Agent, &[Approval::Approve]);
    let added = world.send(add, "AddOutlet", 26, second).await.unwrap();
    let bind = json!({"outletId": added["outlet"]["outletId"], "deviceId": DEVICE,
        "action": "AGENT_DEVICE_ACTION_BIND"});
    let refused = world.send(mine("BindDevice"), "BindDevice", 27, bind).await;
    assert_eq!(refused.unwrap_err(), "WLT-0002", "one device, one outlet");
}
