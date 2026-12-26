// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What others try: foreign objects, the own record, and writing past the module.

use kit_contract::{Approval, Caller};
use serde_json::json;

use crate::behaviour::{fix, money, network, withdrawal};
use crate::seed;
use crate::world::{ME, World};

// Verifies: AGT-011, AGT-012.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_above_or_below_touches_nothing_of_another() {
    let world = network().await;
    let other = kit_contract::testing::OTHER_PERSON;
    // The other person is an agent above, and holds no right in any outlet here.
    world.agent(other, "active");
    world.by_hand(&[
        "UPDATE agents.assistant SET active = false".into(),
        format!("UPDATE agents.agent SET super_agent_id = '{other}' WHERE party_id = '{ME}'"),
    ]);
    let outlet = seed::outlet(1);
    let limits = json!({"outletId": outlet, "partyId": other, "rights": ["AGENT_RIGHT_MANAGE"],
        "limitPerService": money(1), "limitPerDay": money(1)});
    let tries = [
        ("GetFloat", json!({"outletId": outlet})),
        ("ReplaceOutletCode", json!({"outletId": outlet})),
        (
            "BindDevice",
            json!({"outletId": outlet, "deviceId": seed::DEVICE,
                "action": "AGENT_DEVICE_ACTION_UNBIND"}),
        ),
        ("AddAssistant", limits),
        (
            "RemoveAssistant",
            json!({"outletId": outlet, "partyId": other}),
        ),
        (
            "SetOutletStatus",
            json!({"outletId": outlet, "action": "AGENT_OUTLET_ACTION_CLOSE"}),
        ),
        ("PrepareFloatWithdrawal", withdrawal(10, &fix("9.0100"))),
        (
            "PrepareFloatTransfer",
            json!({"outletId": outlet, "toOutletId": seed::outlet(2), "amount": money(10),
                "fix": fix("9.0100")}),
        ),
    ];
    let before = world.effects();
    for (key, (name, request)) in tries.into_iter().enumerate() {
        let operation = kit_contract::Operation::find(agents::OPERATIONS, name).unwrap();
        let access = operation.access.iter().find(|a| a.caller == Caller::Agent);
        let ask = kit_contract::testing::Ask::by(operation, access.unwrap()).another();
        let key = u32::try_from(key).unwrap();
        let refused = world.send(ask, name, key, request).await;
        assert_eq!(refused.unwrap_err(), "WLT-0004", "{name}");
    }
    assert_eq!(world.effects(), before);
    // The one above sees state and figures of the outlet, nothing about persons.
    let see = || World::ask("GetAgent", Caller::Agent, &[]).another();
    let view = world
        .send(see(), "GetAgent", 20, json!({"agentId": ME}))
        .await;
    let view = view.unwrap();
    assert!(view["agent"].is_null(), "{view}");
    let text = view.to_string();
    for hidden in ["xac_", "payoutAccountRef", "sample text", "application"] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    world.outside.state().yes.insert("no_right");
    let refused = world
        .send(see(), "GetAgent", 21, json!({"agentId": ME}))
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");
    world.outside.state().yes.clear();
    // The one below sees nothing of the one above.
    world.by_hand(&["UPDATE agents.agent SET super_agent_id = NULL".into()]);
    let refused = world
        .send(see(), "GetAgent", 22, json!({"agentId": ME}))
        .await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");
}

// Verifies: AGT-003, AGT-113.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_of_the_staff_reviews_or_lifts_the_own_record() {
    let world = network().await;
    world.outside.state().yes.insert("own_record");
    let one = [Approval::Permission, Approval::Reason];
    let two = [Approval::FourEyes, Approval::Reason];
    let tries = [
        (
            "SetAgentStatus",
            two,
            json!({"agentId": ME, "action": "AGENT_STATUS_ACTION_LIFT", "reasonCode": "r"}),
        ),
        (
            "SetOutletStatus",
            two,
            json!({"outletId": seed::outlet(3), "action": "AGENT_OUTLET_ACTION_LIFT"}),
        ),
        (
            "RecordVisit",
            one,
            json!({"agentId": ME, "kind": "AGENT_VISIT_KIND_ROUTINE",
                "result": "AGENT_VISIT_RESULT_PLANNED", "plannedDate": "2026-12-01",
                "reasonCode": "r"}),
        ),
        (
            "DecideOutletMove",
            one,
            json!({"outletId": seed::outlet(1), "decision": "AGENT_DECISION_APPROVE",
                "evidence": [seed::outlet(1)], "reasonCode": "r"}),
        ),
    ];
    for (key, (name, approval, request)) in tries.into_iter().enumerate() {
        let ask = World::ask(name, Caller::Staff, &approval);
        let key = u32::try_from(key).unwrap();
        let refused = world.send(ask, name, key, request).await;
        assert_eq!(refused.unwrap_err(), "WLT-0005", "{name}");
    }
    assert_eq!(world.effects(), 0);
}

// Verifies: AGT-003, AGT-011, AGT-020, AGT-024, AGT-113.
#[tokio::test]
async fn the_database_refuses_the_module_what_no_operation_may_do() {
    let world = World::new().await;
    world.network();
    let open = seed::outlet(1);
    // A suspension that was lifted once, then a new one.
    world.by_hand(&[
        "UPDATE agents.agent SET state = 'suspended' WHERE state = 'active'".into(),
        "UPDATE agents.agent SET state = 'active', lifted_by = '{a,b}' \
         WHERE state = 'suspended'"
            .into(),
    ]);
    world.by_hand(&["UPDATE agents.agent SET state = 'suspended' WHERE state = 'active'".into()]);
    let refused = [
        "UPDATE agents.agent SET state = 'active' WHERE state = 'suspended'".to_owned(),
        "UPDATE agents.agent SET state = 'active', lifted_by = '{a,a}' \
         WHERE state = 'suspended'"
            .to_owned(),
        "UPDATE agents.agent SET state = 'active' WHERE state = 'checking'".to_owned(),
        "UPDATE agents.agent SET state = 'terminated' WHERE state = 'suspended'".to_owned(),
        "DELETE FROM agents.agent".to_owned(),
        "UPDATE agents.outlet SET state = 'open' WHERE state = 'suspended'".to_owned(),
        "UPDATE agents.outlet SET location = '{}'".to_owned(),
        format!("UPDATE agents.outlet SET number = '1234567' WHERE outlet_id = '{open}'"),
        format!(
            "INSERT INTO agents.outlet_device (cause_id, device_id, outlet_id, bound_by) \
             VALUES (gen_random_uuid(), '{}', '{}', 'x')",
            seed::DEVICE,
            seed::outlet(2)
        ),
        "UPDATE agents.outlet_device SET device_id = 'dev_01m8qedc00e008000000000009'".to_owned(),
        "UPDATE agents.visit SET result = 'failed'".to_owned(),
        "DELETE FROM agents.suitability_check".to_owned(),
        format!("UPDATE agents.assistant SET party_id = '{ME}' WHERE outlet_id = '{open}'"),
    ];
    for statement in refused {
        assert!(world.as_module(&statement).is_err(), "{statement}");
    }
}

// Verifies: AGT-002.
// Example: AGT-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_applicant_bound_elsewhere_gets_no_record() {
    let world = World::new().await;
    world.outside.state().application = Some(agents::Application {
        party: kit_ids::PartyId::parse(ME).unwrap(),
        open_agent_application: true,
    });
    world.outside.state().yes.insert("elsewhere");
    let request = json!({"applicationId": "app_01m8qedc00e008000000000001",
        "classCode": "retail", "payoutAccountRef": "xac_01m8qedc00e008000000000001"});
    let ask = World::ask("Apply", Caller::Agent, &[]);
    let refused = world.send(ask, "Apply", 1, request).await;
    assert_eq!(refused.unwrap_err(), "WLT-2050");
    assert_eq!(world.db.ask("SELECT count(*) FROM agents.agent"), "0");
}
