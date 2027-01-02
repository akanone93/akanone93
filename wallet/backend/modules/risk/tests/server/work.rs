// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work on a case besides deciding it: given back, linked and added to; and the links of
//! staff. Each once for a key, with the right of the kind, and never by one concerned.

use kit_contract::testing::{Ask, Less};
use kit_contract::{Admitted, Caller, Declared, Refusal, Value};
use risk::{RiskApi, RiskError, op};

use crate::faults::{PAYEE, hold_large};
use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{OTHER, PARTY, World, payment};

/// Whether the request layer would admit a call of this operation from nobody it names.
fn staff_only<O: Declared>() -> bool {
    let without = Ask::new(O::OPERATION, Caller::Staff)
        .and_then(|ask| ask.without(Less::Right).call())
        .is_some_and(|call| Admitted::<O>::check(&call).is_ok());
    !without
        && Ask::new(O::OPERATION, Caller::Customer).is_none()
        && Ask::new(O::OPERATION, Caller::System).is_none()
}

impl World {
    /// A fraud case about this subject, with the person as its party.
    pub(crate) async fn fraud(&self, key: u32, subject: &str) -> String {
        let call = by::<op::OpenCase>(ANNA, None, key);
        let body = request::<op::OpenCase>(serde_json::json!({
            "kind":"RISK_CASE_KIND_FRAUD","subjectId":subject,"partyIds":[PARTY]}));
        assert_eq!(code(run!(self, open_case, call, body)), "done");
        self.case_of("fraud").0
    }

    async fn returned(&self, key: u32, id: &str, etag: &str, reason: &str) -> String {
        let call = by::<op::ReturnCase>(CARA, None, key);
        let body = serde_json::json!({"caseId":id,"etag":etag,"reasonCode":reason});
        let body = request::<op::ReturnCase>(body);
        code(run!(self, return_case, call, body))
    }

    async fn linked(&self, who: &str, key: u32, one: &str, other: &str) -> String {
        let call = by::<op::LinkCases>(who, None, key);
        let body = request::<op::LinkCases>(serde_json::json!({"caseId":one,
            "otherCaseId":other,"relation":"RISK_CASE_RELATION_SAME_PERSON"}));
        code(run!(self, link_cases, call, body))
    }

    async fn added(&self, who: &str, key: u32, id: &str, what: Value) -> String {
        let call = by::<op::AddEvidence>(who, None, key);
        let mut body = serde_json::json!({"caseId":id,"kind":"RISK_EVIDENCE_KIND_DOCUMENT"});
        for (name, value) in what.as_object().into_iter().flatten() {
            body[name] = value.clone();
        }
        let body = request::<op::AddEvidence>(body);
        code(run!(self, add_evidence, call, body))
    }

    /// The ID of the newest screening case of an unclear payment.
    async fn screening_case(&self) -> String {
        self.screen(90).await;
        self.case_of("screening").0
    }
}

// Verifies: RSK-091, RSK-092.
#[tokio::test]
async fn the_leader_gives_a_claimed_case_back_once() {
    let world = World::new(&[]).await;
    assert!(staff_only::<op::ReturnCase>());
    let id = world.fraud(1, OTHER).await;
    assert_eq!(world.claim(2, "fraud", ANNA).await, "done");
    let etag = world.case_of("fraud").1;
    world.link(CARA, PARTY, PAYEE);
    let own = world.returned(3, &id, &etag, "shift").await;
    assert!(own.contains("NOT_FOUND"), "{own}");
    world.link(CARA, "none", PARTY);
    let related = world.returned(4, &id, &etag, "shift").await;
    assert!(related.contains("CONFLICT_OF_INTEREST"), "{related}");
    world.link(CARA, "none", "none");
    assert_eq!(world.returned(5, &id, &etag, "shift").await, "done");
    assert_eq!(world.returned(5, &id, &etag, "shift").await, "done");
    let other = world.returned(5, &id, &etag, "other").await;
    assert!(other.contains("KEY_REUSED"), "{other}");
    let row = "SELECT state || ' ' || coalesce(assigned_to, '-') || ' ' || revision
        FROM risk.case_file";
    assert_eq!(world.db.ask(row), "open - 3");
    let again = world.returned(6, &id, "3", "shift").await;
    assert!(again.contains("CHANGED"), "{again}");
}

// Verifies: RSK-097, RSK-092, RSK-084.
#[tokio::test]
async fn cases_are_linked_by_one_who_may_work_on_both() {
    let world = World::new(&[]).await;
    assert!(staff_only::<op::LinkCases>());
    let one = world.fraud(1, OTHER).await;
    let other = world.fraud(2, PAYEE).await;
    assert!(world.linked(ANNA, 3, &one, &one).await.contains("WLT-0002"));
    world.link(ANNA, PARTY, PAYEE);
    let own = world.linked(ANNA, 4, &one, &other).await;
    assert!(own.contains("NOT_FOUND"), "{own}");
    world.link(ANNA, "none", PARTY);
    let related = world.linked(ANNA, 5, &one, &other).await;
    assert!(related.contains("CONFLICT_OF_INTEREST"), "{related}");
    world.link(ANNA, "none", "none");
    // A screening case takes the right of screening, which linking does not carry.
    let screened = world.screening_case().await;
    let lacking = world.linked(ANNA, 6, &one, &screened).await;
    assert!(lacking.contains("NOT_FOUND"), "{lacking}");
    assert_eq!(world.linked(ANNA, 7, &one, &other).await, "done");
    assert_eq!(world.linked(ANNA, 7, &one, &other).await, "done");
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.case_link"), "1");
    world.denied("DELETE FROM risk.case_link", "42501", "permission denied");
    world.tamper(&format!(
        "UPDATE risk.case_file SET kind = 'aml' WHERE subject = '{PAYEE}'"
    ));
    let hidden = world.linked(ANNA, 8, &one, &other).await;
    assert!(hidden.contains("NOT_FOUND"), "{hidden}");
}

// Verifies: RSK-097, RSK-092, RSK-084.
#[tokio::test]
async fn evidence_is_added_once_and_only_to_an_open_case() {
    let world = World::new(&[]).await;
    assert!(staff_only::<op::AddEvidence>());
    let id = world.fraud(1, OTHER).await;
    let reference = serde_json::json!({"reference":"mov_1"});
    let both = serde_json::json!({"reference":"mov_1","file":file("application_pdf", "10")});
    assert!(world.added(ANNA, 2, &id, both).await.contains("WLT-0002"));
    let none = serde_json::json!({});
    assert!(world.added(ANNA, 3, &id, none).await.contains("WLT-0002"));
    for (key, kind, size) in [(4, "text_html", "10"), (5, "application_pdf", "20000000")] {
        let what = serde_json::json!({"file":file(kind, size)});
        let refused = world.added(ANNA, key, &id, what).await;
        assert!(refused.contains("FILE_NOT_ACCEPTED"), "{refused}");
    }
    let good = serde_json::json!({"file":file("application_pdf", "10")});
    *world.around.no_files.lock().unwrap() = true;
    let refused = world.added(ANNA, 6, &id, good.clone()).await;
    assert!(refused.contains("FILE_NOT_ACCEPTED"), "{refused}");
    *world.around.no_files.lock().unwrap() = false;
    world.link(ANNA, PARTY, PAYEE);
    let own = world.added(ANNA, 7, &id, reference.clone()).await;
    assert!(own.contains("NOT_FOUND"), "{own}");
    world.link(ANNA, "none", PARTY);
    let related = world.added(ANNA, 8, &id, reference.clone()).await;
    assert!(related.contains("CONFLICT_OF_INTEREST"), "{related}");
    world.link(ANNA, "none", "none");
    let screened = world.screening_case().await;
    let lacking = world.added(ANNA, 9, &screened, reference.clone()).await;
    assert!(lacking.contains("NOT_FOUND"), "{lacking}");
    assert_eq!(world.added(ANNA, 10, &id, reference.clone()).await, "done");
    assert_eq!(world.added(ANNA, 10, &id, reference.clone()).await, "done");
    assert_eq!(world.added(ANNA, 11, &id, good).await, "done");
    let rows = "SELECT count(*) FROM risk.evidence";
    assert_eq!(world.db.ask(rows), "2");
    world.tamper(
        "UPDATE risk.case_file SET state = 'decided', result = 'false_alarm',
         decided_by = 'stf_1' WHERE kind = 'fraud'",
    );
    let late = world.added(ANNA, 12, &id, reference).await;
    assert!(late.contains("CHANGED"), "{late}");
}

fn file(media_type: &str, size: &str) -> Value {
    serde_json::json!({"fileId":"00000000-0000-4000-8000-000000000009","position":0,
        "data":"eA==","mediaType":media_type,"size":size})
}

impl World {
    async fn staff_link(&self, key: u32, about: &str) -> String {
        let call = by::<op::PutStaffLink>(ANNA, Some(BORIS), key);
        let body = request::<op::PutStaffLink>(serde_json::json!({"link":{"staffId":about,
            "ownPartyId":PARTY,"relatedPartyIds":[PAYEE]},"reasonCode":"declared"}));
        code(run!(self, put_staff_link, call, body))
    }

    async fn staff_links(&self, size: u32, after: Option<&str>) -> (Vec<String>, Option<String>) {
        let ask = Ask::new(<op::ListStaffLinks as Declared>::OPERATION, Caller::Staff);
        let call = ask.unwrap().call().unwrap();
        let call = Admitted::<op::ListStaffLinks>::check(&call).unwrap();
        let mut body = serde_json::json!({ "pageSize": size });
        if let Some(after) = after {
            body["pageToken"] = after.into();
        }
        let body = request::<op::ListStaffLinks>(body);
        let mut ctx = self.context();
        let found: Result<_, Refusal<RiskError>> =
            self.module.list_staff_links(&mut ctx, &call, body).await;
        let found = found.unwrap();
        let staff = found.links.iter().map(|l| l.staff_id.to_string()).collect();
        (staff, found.next_page_token.map(|t| t.as_str().to_owned()))
    }
}

// Verifies: RSK-092.
#[tokio::test]
async fn links_of_staff_are_listed_by_pages() {
    let world = World::new(&[hold_large()]).await;
    assert!(staff_only::<op::ListStaffLinks>());
    for (key, about) in [(1, ANNA), (2, BORIS)] {
        let own = world.staff_link(key, about).await;
        assert!(own.contains("CONFLICT_OF_INTEREST"), "{own}");
    }
    assert_eq!(world.staff_link(3, CARA).await, "done");
    assert_eq!(world.staff_link(3, CARA).await, "done");
    let other = "stf_01jv000000e00800000000000m";
    assert_eq!(world.staff_link(4, other).await, "done");
    for (about, party, concerned) in [
        (CARA, PARTY, true),
        (CARA, PAYEE, true),
        (CARA, "pty_01jv000000e0080000000000zz", false),
        (ANNA, PARTY, false),
    ] {
        let ask = Ask::new(<op::CheckStaffLink as Declared>::OPERATION, Caller::System);
        let ask = ask.unwrap().from_module(kit_contract::Module::Agents);
        let call = Admitted::<op::CheckStaffLink>::check(&ask.call().unwrap()).unwrap();
        let body = request::<op::CheckStaffLink>(
            serde_json::json!({ "staffId": about, "partyId": party }),
        );
        let mut ctx = world.context();
        let found = world.module.check_staff_link(&mut ctx, &call, body).await;
        assert_eq!(found.unwrap().concerned, concerned, "{about} {party}");
    }
    let (first, next) = world.staff_links(1, None).await;
    assert_eq!(first.len(), 1);
    let (second, last) = world.staff_links(2, next.as_deref()).await;
    assert_eq!((second.len(), last), (1, None));
    assert_ne!(first, second);
    // A link that was put acts at once.
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    let own = world.claim(5, "held_movement", CARA).await;
    assert!(own.contains("NOT_FOUND"), "{own}");
}

// Verifies: RSK-091.
#[tokio::test(flavor = "multi_thread")]
async fn a_case_is_opened_once_for_each_key() {
    let world = World::new(&[]).await;
    let open = |key, subject: &'static str| {
        let call = by::<op::OpenCase>(ANNA, None, key);
        let body = request::<op::OpenCase>(serde_json::json!({
            "kind":"RISK_CASE_KIND_FRAUD","subjectId":subject,"partyIds":[PARTY]}));
        let world = &world;
        async move { code(run!(world, open_case, call, body)) }
    };
    let (one, two) = tokio::join!(open(1, OTHER), open(1, OTHER));
    assert_eq!((one.as_str(), two.as_str()), ("done", "done"));
    assert_eq!(open(1, OTHER).await, "done");
    assert!(open(1, PAYEE).await.contains("KEY_REUSED"));
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.case_file"), "1");
}
