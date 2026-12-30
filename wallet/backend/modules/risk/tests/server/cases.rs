// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Working on cases: who sees them, who closes them, and what stays.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Refusal, UuidText, Value, Wire};
use risk::{RiskApi, RiskError, op};

use crate::faults::{PAYEE, hold_large};
use crate::monitoring::watch;
use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{OTHER, PARTY, World, admitted, payment};

impl World {
    /// The cases that this person lists, as their kinds.
    async fn listed(&self, who: &str) -> Vec<&'static str> {
        let call = by::<op::ListCases>(who, None, 1);
        let body = request::<op::ListCases>(serde_json::json!({}));
        let mut ctx = self.context();
        let found: Result<_, Refusal<RiskError>> =
            self.module.list_cases(&mut ctx, &call, body).await;
        found.unwrap().cases.iter().map(|c| c.kind.code()).collect()
    }

    async fn shown(&self, who: &str, id: &str) -> String {
        let call = by::<op::GetCase>(who, None, 2);
        let body = request::<op::GetCase>(serde_json::json!({"caseId":id}));
        let mut ctx = self.context();
        let found: Result<_, Refusal<RiskError>> =
            self.module.get_case(&mut ctx, &call, body).await;
        code(found)
    }
}

// Verifies: RSK-084, RSK-092. Example: RSK-084/a.
#[tokio::test]
async fn restricted_and_own_cases_are_in_no_list_and_answer_as_unknown() {
    let world = World::new(&[watch("mule"), hold_large()]).await;
    world.arrived(1, PARTY, 3).await;
    world.outcome(1, &payment(2, 5_000, PAYEE)).await;
    world.upkeep().await;
    assert_eq!(world.listed(ANNA).await, vec!["held_movement"]);
    let aml = world.case_of("aml").0;
    let unknown = "cas_01m8qedc00e008000000000001";
    assert_eq!(
        world.shown(ANNA, &aml).await,
        world.shown(ANNA, unknown).await
    );
    let held = world.case_of("held_movement").0;
    assert_eq!(world.shown(ANNA, &held).await, "done");
    let kept = "SELECT kind || ' ' || (reference LIKE 'mov_%')::text FROM risk.evidence";
    assert_eq!(world.db.ask(kept), "movement true");
    world.tamper(&format!(
        "INSERT INTO risk.staff_link (staff, own_party) VALUES ('{ANNA}', '{PAYEE}')"
    ));
    assert_eq!(world.listed(ANNA).await, Vec::<&str>::new());
    assert!(world.shown(ANNA, &held).await.contains("NOT_FOUND"));
}

// Verifies: RSK-090, RSK-091. Example: RSK-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_decisions_at_the_same_time_have_one_result() {
    let world = World::new(&[hold_large()]).await;
    world.around.settings.lock().unwrap().release_limit = Some(9_000);
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    assert_eq!(world.claim(1, "held_movement", ANNA).await, "done");
    let none = || serde_json::json!({});
    let release = world.decide_on(
        2,
        "held_movement",
        (ANNA, None),
        ("DECIDE", "RELEASE"),
        none(),
    );
    let reject = world.decide_on(
        3,
        "held_movement",
        (ANNA, None),
        ("DECIDE", "REJECT"),
        none(),
    );
    let (a, b) = tokio::join!(release, reject);
    let done = [&a, &b].iter().filter(|r| *r == &"done").count();
    assert_eq!(done, 1, "{a} {b}");
    let refused = if a == "done" { b } else { a };
    assert!(refused.contains("CHANGED"), "{refused}");
    let again = "UPDATE risk.case_file SET result = 'release'";
    world.denied(again, "WC003", "a decided case stays");
    let late = "INSERT INTO risk.evidence (case_id, kind, reference, added_by)
        SELECT id, 'other', 'x', 'stf_1' FROM risk.case_file";
    world.denied(late, "WC003", "a decided case takes no evidence");
}

// Verifies: RSK-092, RSK-097.
#[tokio::test]
async fn only_the_one_assigned_closes_and_a_claim_runs_out() {
    let world = World::new(&[hold_large()]).await;
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    assert_eq!(world.claim(1, "held_movement", ANNA).await, "done");
    // Another person neither takes it over nor decides it.
    let (id, revision) = world.case_of("held_movement");
    let ask = Ask::new(op::AssignCase::OPERATION, Caller::Staff).unwrap();
    let ask = ask.another().holding("wallet.risk.decide");
    let key = UuidText::parse("00000000-0000-4000-9000-000000000002").unwrap();
    let call = Admitted::<op::AssignCase>::check(&ask.call().unwrap().with_key(key)).unwrap();
    let body = serde_json::json!({"caseId":id,"etag":revision,"assignee":CARA});
    let body = request::<op::AssignCase>(body);
    let taken = code(run!(world, assign_case, call, body));
    assert!(taken.contains("NOT_ALLOWED"), "{taken}");
    let none = serde_json::json!({});
    let other = world.decide_on(3, "held_movement", (CARA, None), ("DECIDE", "REJECT"), none);
    assert!(other.await.contains("CASE_NOT_ASSIGNED"));
    let forced = format!(
        "UPDATE risk.case_file SET state = 'decided', result = 'reject', decided_by = '{CARA}'"
    );
    world.denied(&forced, "WC003", "this case is not decided so");
    world.upkeep().await;
    assert_eq!(world.db.ask("SELECT state FROM risk.case_file"), "assigned");
    world.tamper("UPDATE risk.case_file SET touched_at = now() - interval '2 hours'");
    world.upkeep().await;
    assert_eq!(world.db.ask("SELECT state FROM risk.case_file"), "open");
}

// Verifies: RSK-092.
#[tokio::test]
async fn nobody_writes_their_own_links() {
    let world = World::new(&[]).await;
    for (key, staff, done) in [(1, CARA, true), (2, ANNA, false), (3, BORIS, false)] {
        let call = by::<op::PutStaffLink>(ANNA, Some(BORIS), key);
        let body: Value = serde_json::json!({"reasonCode":"declared",
            "link":{"staffId":staff,"ownPartyId":PARTY,"relatedPartyIds":[OTHER]}});
        let body = request::<op::PutStaffLink>(body);
        let found = code(run!(world, put_staff_link, call, body));
        assert_eq!(found == "done", done, "{staff}: {found}");
    }
    let own = "INSERT INTO risk.staff_link (staff, own_party, first_staff, second_staff)
        VALUES ('stf_1', 'pty_1', 'stf_1', 'stf_2')";
    world.denied(own, "23514", "staff_link_two");
}

// Verifies: RSK-097.
#[tokio::test]
async fn a_report_of_a_customer_is_opened_for_trust_alone_and_follows_the_decided_one() {
    let world = World::new(&[]).await;
    let subject = "frp_01m8qedc00e008000000000001";
    let body = serde_json::json!({"kind":"RISK_CASE_KIND_CUSTOMER_REPORT","subjectId":subject,
        "partyIds":[PARTY],"dueAt":"2099-01-01T00:00:00.000Z"});
    let call = admitted::<op::OpenCase>(Caller::System, 1, &[]);
    let request = <op::OpenCase as Declared>::Request::accept(body).unwrap();
    // The sample's module is not `trust`.
    let found = code(run!(world, open_case, call, request));
    assert!(found.contains("INVALID"), "{found}");
    let staff = by::<op::OpenCase>(ANNA, None, 2);
    assert_eq!(code(run!(world, open_case, staff, request)), "done");
    assert_eq!(world.claim(3, "customer_report", ANNA).await, "done");
    let none = serde_json::json!({});
    let step = ("DECIDE", "NOT_CONFIRMED");
    let done = world.decide_on(4, "customer_report", (ANNA, None), step, none);
    assert_eq!(done.await, "done");
    let again = by::<op::OpenCase>(ANNA, None, 5);
    assert_eq!(code(run!(world, open_case, again, request)), "done");
    let linked = "SELECT count(*) FROM risk.case_link WHERE relation = 'follows'";
    assert_eq!(world.db.ask(linked), "1");
}
