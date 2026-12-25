// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cases of the kinds `aml` and `insider` opened by hand (W-0022, P1 15).

use kit_contract::testing::{Ask, Less};
use kit_contract::{Admitted, Approval, Caller, Declared, UuidText, Value};
use risk::{RiskApi, op};

use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{PARTY, World};

const AML: &str = "wallet.risk.open_aml";
const INSIDER: &str = "wallet.risk.open_insider";

/// ANNA with this one right.
fn holding(right: &'static str, key: u32) -> Admitted<op::OpenCase> {
    let call = Ask::new(op::OpenCase::OPERATION, Caller::Staff)
        .unwrap()
        .holding(right)
        .showing(&[Approval::Permission, Approval::Reason])
        .call()
        .unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-9100-{key:012}")).unwrap();
    Admitted::check(&call.with_key(key)).unwrap()
}

fn case_of(kind: &str, subject: &str, reason: Option<&str>) -> Value {
    let kind = format!("RISK_CASE_KIND_{kind}");
    let mut body = serde_json::json!({"kind": kind, "subjectId": subject});
    if let Some(reason) = reason {
        body["reasonCode"] = reason.into();
    }
    body
}

async fn open(world: &World, right: &'static str, key: u32, body: Value) -> String {
    let call = holding(right, key);
    let body = request::<op::OpenCase>(body);
    code(run!(world, open_case, call, body))
}

fn ask(world: &World, sql: &str) -> String {
    world.db.ask(sql)
}

async fn claimed(world: &World, who: &str, key: u32, id: &str) -> String {
    let call = by::<op::AssignCase>(who, None, key);
    let body = serde_json::json!({"caseId": id, "etag": "1", "assignee": who});
    let body = request::<op::AssignCase>(body);
    code(run!(world, assign_case, call, body))
}

fn newest(world: &World) -> String {
    let hex = ask(
        world,
        "SELECT id::text FROM risk.case_file ORDER BY id DESC LIMIT 1",
    );
    let bytes = u128::from_str_radix(&hex.trim().replace('-', ""), 16).unwrap();
    kit_ids::CaseId::from_bytes(bytes.to_be_bytes())
        .unwrap()
        .to_string()
}

fn link(world: &World, staff: &str, own: &str, related: &str) {
    world.tamper(&format!(
        "INSERT INTO risk.staff_link (staff, own_party, related) \
         VALUES ('{staff}', '{own}', \
         array_remove(ARRAY['{related}'], ''))"
    ));
}

// Verifies: RSK-092.
#[test]
fn opening_needs_the_signature_and_a_reason() {
    let without = Ask::new(op::OpenCase::OPERATION, Caller::Staff)
        .and_then(|ask| ask.without(Less::Right).call());
    assert!(without.is_none_or(|call| Admitted::<op::OpenCase>::check(&call).is_err()));
    let no_reason = Ask::new(op::OpenCase::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission]);
    assert!(Admitted::<op::OpenCase>::check(&no_reason.call().unwrap()).is_err());
}

// Verifies: RSK-092, STF-015.
#[tokio::test(flavor = "multi_thread")]
async fn each_kind_has_its_own_right_a_reason_and_a_record() {
    let world = World::new(&[]).await;
    let aml = case_of("AML", PARTY, Some("pattern"));
    for (right, body) in [
        ("wallet.risk.decide", aml.clone()),
        (INSIDER, aml.clone()),
        (AML, case_of("INSIDER", CARA, Some("pattern"))),
        (AML, case_of("FRAUD", PARTY, Some("pattern"))),
    ] {
        let refused = open(&world, right, 1, body).await;
        assert!(refused.contains("NOT_ALLOWED"), "{right}: {refused}");
    }
    let no_reason = open(&world, AML, 2, case_of("AML", PARTY, None)).await;
    assert!(no_reason.contains("WLT-0002"), "{no_reason}");
    let movement = case_of("AML", "mov_01m8qedc00e008000000000001", Some("pattern"));
    let refused = open(&world, AML, 3, movement).await;
    assert!(refused.contains("WLT-0002"), "{refused}");
    assert_eq!(open(&world, AML, 4, aml.clone()).await, "done");
    assert_eq!(open(&world, AML, 4, aml).await, "done");
    let records = "SELECT count(*) || ' ' || min(reason_code) FROM risk.case_opening";
    assert_eq!(ask(&world, records), "1 pattern");
    for change in [
        "UPDATE risk.case_opening SET reason_code = 'x'",
        "DELETE FROM risk.case_opening",
    ] {
        world.denied(change, "", "");
    }
}

// Verifies: STF-015, RSK-084.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_opens_about_oneself_a_relative_or_somebody_one_leads() {
    let world = World::new(&[]).await;
    link(&world, ANNA, "pty_01m8qedc00e008000000000007", PARTY);
    let own = case_of("AML", "pty_01m8qedc00e008000000000007", Some("r"));
    let relative = case_of("AML", PARTY, Some("r"));
    let oneself = case_of("INSIDER", ANNA, Some("r"));
    for (key, right, body) in [(1, AML, own), (2, AML, relative), (3, INSIDER, oneself)] {
        let refused = open(&world, right, key, body).await;
        assert!(refused.contains("WLT-1705"), "{refused}");
    }
    let about = case_of("INSIDER", CARA, Some("r"));
    *world.around.teams.lock().unwrap() = None;
    let refused = open(&world, INSIDER, 4, about.clone()).await;
    assert!(refused.contains("NOT_ALLOWED"), "{refused}");
    *world.around.teams.lock().unwrap() = Some(vec![(ANNA.into(), CARA.into())]);
    let refused = open(&world, INSIDER, 5, about).await;
    assert!(refused.contains("WLT-1705"), "{refused}");
    assert_eq!(ask(&world, "SELECT count(*) FROM risk.case_file"), "0");
}

// Verifies: RSK-084, RSK-092.
#[tokio::test(flavor = "multi_thread")]
async fn a_case_insider_is_in_nothing_of_the_concerned_or_their_leader() {
    let world = World::new(&[]).await;
    let about = case_of("INSIDER", CARA, Some("r"));
    assert_eq!(open(&world, INSIDER, 1, about).await, "done");
    let id = newest(&world);
    for who in [CARA, ANNA] {
        if who == ANNA {
            *world.around.teams.lock().unwrap() = Some(vec![(ANNA.into(), CARA.into())]);
        }
        let refused = claimed(&world, who, 2, &id).await;
        assert!(refused.contains("WLT-0004"), "{who}: {refused}");
    }
    *world.around.teams.lock().unwrap() = None;
    let refused = claimed(&world, ANNA, 3, &id).await;
    assert!(refused.contains("WLT-0004"), "{refused}");
    *world.around.teams.lock().unwrap() = Some(vec![(BORIS.into(), CARA.into())]);
    let call = by::<op::ListCases>(CARA, None, 4);
    let body = request::<op::ListCases>(serde_json::json!({}));
    let mut context = world.context();
    let listed = world.module.list_cases(&mut context, &call, body).await;
    assert_eq!(listed.unwrap().cases.len(), 0);
    assert_eq!(claimed(&world, ANNA, 5, &id).await, "done");
}
