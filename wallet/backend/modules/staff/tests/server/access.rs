// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Emergency access, the confirmation of rights and the tools that use the sign-in.

use kit_contract::{Base64, Code, UuidText, WebAddress};
use kit_ids::StaffId;
use staff::{
    ApproveEmergencyRequest, CheckEmergencyRequest, DecideReviewRequest, PutClientRequest,
    RequestEmergencyRequest, StaffCheckResult, StaffGroup, StaffReviewDecision, op,
};

use crate::flow::{
    CONSOLE, as_module, as_owner, held, newest, open, refused_with, role, row, sign_at, signed_by,
    waited,
};
use crate::world::{Key, PORTAL, Person, World, base64, change, why};

const REQUEST: &str = "wallet.staff.emergency_request";
const APPROVE: &str = "wallet.staff.emergency_approve";

struct Staffed {
    world: World,
    admins: (Person, Person),
    engineers: (Person, Person),
    officers: (Person, Person),
}

async fn staffed() -> Staffed {
    let (world, a, b) = open().await;
    let engineers = (world.member("eng1"), world.member("eng2"));
    let officers = (world.member("off1"), world.member("off2"));
    for person in [&engineers.0, &engineers.1] {
        world.grant(person.id, "engineer", &[REQUEST]);
    }
    for person in [&officers.0, &officers.1] {
        world.grant(person.id, "officer", &[APPROVE]);
    }
    Staffed {
        world,
        admins: (a, b),
        engineers,
        officers,
    }
}

impl Staffed {
    async fn request(&self, procedure: &str, life: Option<&str>) -> Result<UuidText, String> {
        let request = RequestEmergencyRequest {
            person_id: self.engineers.0.id,
            cell_id: self.world.cell(),
            procedure: Code::parse(procedure).unwrap(),
            reason_code: Code::parse("day_not_closed").unwrap(),
            life: life.map(|text| kit_contract::Duration::parse(text).unwrap()),
        };
        let by = (self.engineers.0.id, Some(self.engineers.1.id));
        let admitted = self.world.by::<op::RequestEmergency>(by.0, by.1);
        let done = change!(self.world, request_emergency, admitted, request);
        done.map(|answer| answer.emergency.id)
            .map_err(|failed| format!("{failed:?}"))
    }

    async fn approve(&self, id: &UuidText) -> Result<(), String> {
        let request = ApproveEmergencyRequest {
            emergency_id: id.clone(),
            reason_code: Code::parse("confirmed").unwrap(),
        };
        let admitted = self
            .world
            .by::<op::ApproveEmergency>(self.officers.0.id, Some(self.officers.1.id));
        let done = change!(self.world, approve_emergency, admitted, request);
        done.map(drop).map_err(|failed| format!("{failed:?}"))
    }

    async fn check(&self, id: &UuidText, by: (StaffId, StaffId), finding: bool) -> String {
        let request = CheckEmergencyRequest {
            emergency_id: id.clone(),
            result: if finding {
                StaffCheckResult::Finding
            } else {
                StaffCheckResult::InOrder
            },
            reason_code: Code::parse("checked").unwrap(),
        };
        let admitted = self.world.by::<op::CheckEmergency>(by.0, Some(by.1));
        let done = change!(self.world, check_emergency, admitted, request);
        done.map_or_else(|failed| format!("{failed:?}"), |_| "done".to_owned())
    }

    fn active(&self, procedure: &str) -> String {
        self.world.db.ask(&format!(
            "SELECT staff.emergency_active('{}', '{procedure}', cell_id) FROM staff.emergency",
            row(self.engineers.0.id)
        ))
    }

    async fn approved(&self) -> UuidText {
        let id = self.request("day.repeat", None).await.unwrap();
        let change = newest(&self.world, "staff.ApproveEmergency");
        let requester = &self.engineers.0;
        signed_by(&self.world, change, requester, &self.officers.0).await;
        let second = (self.officers.1.id, &self.officers.1.keys[0], PORTAL);
        sign_at(&self.world, change, second).await.unwrap();
        self.approve(&id).await.unwrap();
        id
    }
}

// Verifies: STF-040.
#[tokio::test]
async fn an_access_needs_a_delivered_procedure_two_approvers_and_an_end() {
    let s = staffed().await;
    let unknown = s.request("shell.open", None).await.unwrap_err();
    assert!(unknown.contains("EMERGENCY_NOT_POSSIBLE"), "{unknown}");
    let long = s.request("day.repeat", Some("5 h")).await.unwrap_err();
    assert!(long.contains("WLT-0002"), "{long}");
    let id = s.request("day.repeat", None).await.unwrap();
    let none = s.approve(&id).await.unwrap_err();
    assert!(none.contains("SIGNATURE_NEEDED"), "{none}");
    let change = newest(&s.world, "staff.ApproveEmergency");
    signed_by(&s.world, change, &s.engineers.0, &s.officers.0).await;
    let one = s.approve(&id).await.unwrap_err();
    assert!(one.contains("SIGNATURE_NEEDED"), "{one}");
    let force = "UPDATE staff.emergency SET from_at = now(), until_at = now() + interval '1 hour'";
    refused_with(as_module(&s.world, force), "42501", "emergency");
    refused_with(
        as_owner(&s.world, force),
        "WC003",
        "an access starts after two approvals",
    );
    let second = (s.officers.1.id, &s.officers.1.keys[0], CONSOLE);
    sign_at(&s.world, change, second).await.unwrap();
    assert_eq!(s.active("day.repeat"), "f");
    s.approve(&id).await.unwrap();
    assert_eq!(s.active("day.repeat"), "t");
    let lasts = "SELECT until_at - from_at FROM staff.emergency";
    assert_eq!(s.world.db.ask(lasts), "02:00:00");
    // Another procedure is not covered, and no right of the wallet system comes with it.
    assert_eq!(s.active("cell.restore"), "f");
    assert!(!held(&s.world, s.engineers.0.id, "wallet.ledger.view"));
    let endless = "UPDATE staff.emergency SET until_at = NULL";
    refused_with(
        as_owner(&s.world, endless),
        "WC003",
        "an access cannot change so",
    );
    let notice = "SELECT count(*) FROM staff.kit_outbox WHERE kind = 'staff.emergencyStarted.v1'";
    assert_eq!(s.world.db.ask(notice), "1");
}

// Verifies: STF-042, STF-040.
#[tokio::test]
async fn an_unchecked_access_blocks_the_next_and_a_refused_check_ends_it() {
    let s = staffed().await;
    let id = s.approved().await;
    let blocked = s.request("cell.restore", None).await.unwrap_err();
    assert!(blocked.contains("EMERGENCY_NOT_POSSIBLE"), "{blocked}");
    let officers = (s.officers.0.id, s.officers.1.id);
    let early = s.check(&id, officers, false).await;
    assert!(early.contains("CHANGE_OVER"), "{early}");
    let own = s
        .check(&id, (s.engineers.0.id, s.officers.0.id), true)
        .await;
    assert!(
        own.contains("STAFF_RIGHT_MISSING") || own.contains("OWN_RECORD"),
        "{own}"
    );
    assert_eq!(s.check(&id, officers, true).await, "done");
    assert_eq!(s.active("day.repeat"), "f");
    let undone = "UPDATE staff.emergency SET result = 'in_order'";
    refused_with(
        as_owner(&s.world, undone),
        "WC003",
        "an access cannot change so",
    );
    s.request("cell.restore", None).await.unwrap();
}

// Verifies: STF-024.
// Verifies: SCR-093.
#[tokio::test]
async fn a_right_that_the_head_of_the_unit_does_not_confirm_ends() {
    let s = staffed().await;
    let head = s.world.member("head");
    s.world
        .grant(head.id, "unit_head", &["wallet.staff.review"]);
    s.world.arrange(&format!(
        "UPDATE staff.assignment_right SET confirmed_at = now() - interval '4 months' \
         WHERE person_id IN ('{}', '{}', '{}')",
        row(s.engineers.0.id),
        row(s.engineers.1.id),
        row(head.id)
    ));
    let mut context = s.world.context();
    s.world.module.follow_time(&mut context).await.unwrap();
    let review = |person: StaffId| {
        let found = s.world.db.ask(&format!(
            "SELECT id FROM staff.review WHERE person_id = '{}'",
            row(person)
        ));
        UuidText::parse(&found).unwrap()
    };
    let decide = |by: StaffId, id: UuidText, decision: StaffReviewDecision| {
        let admitted = s.world.by::<op::DecideReview>(by, None);
        let request = DecideReviewRequest {
            review_id: id,
            decision,
        };
        (admitted, request)
    };
    let confirm = StaffReviewDecision::Confirm;
    let (admitted, request) = decide(head.id, review(head.id), confirm);
    let own = why(change!(s.world, decide_review, admitted, request));
    assert!(own.contains("OWN_RECORD"), "{own}");
    let (admitted, request) = decide(s.admins.0.id, review(s.engineers.0.id), confirm);
    let stranger = why(change!(s.world, decide_review, admitted, request));
    assert!(stranger.contains("STAFF_RIGHT_MISSING"), "{stranger}");
    let (admitted, request) = decide(head.id, review(s.engineers.0.id), confirm);
    change!(s.world, decide_review, admitted, request).unwrap();
    // The other review passes its 14 days.
    s.world.arrange(
        "UPDATE staff.review SET due_at = now() - interval '1 minute' WHERE decision IS NULL",
    );
    s.world.module.follow_time(&mut context).await.unwrap();
    assert!(held(&s.world, s.engineers.0.id, REQUEST));
    assert!(!held(&s.world, s.engineers.1.id, REQUEST));
}

// Verifies: STF-023.
#[tokio::test]
async fn an_unused_right_ends_after_a_notice_of_fourteen_days() {
    let s = staffed().await;
    let who = row(s.engineers.0.id);
    s.world.arrange(&format!(
        "UPDATE staff.assignment_right SET last_used_at = now() - interval '91 days' \
         WHERE person_id = '{who}'"
    ));
    let mut context = s.world.context();
    s.world.module.follow_time(&mut context).await.unwrap();
    assert!(held(&s.world, s.engineers.0.id, REQUEST));
    // The holder is told, once.
    s.world.module.follow_time(&mut context).await.unwrap();
    let told = "SELECT count(DISTINCT id) > 0 FROM staff.kit_outbox \
                WHERE kind = 'staff.rightEndsSoon.v1'";
    assert_eq!(s.world.db.ask(told), "t");
    s.world.arrange(&format!(
        "UPDATE staff.assignment_right SET noticed_at = now() - interval '15 days' \
         WHERE person_id = '{who}'"
    ));
    s.world.module.follow_time(&mut context).await.unwrap();
    assert!(!held(&s.world, s.engineers.0.id, REQUEST));
    // A use takes a notice back: the next time without use is announced anew.
    let other = row(s.engineers.1.id);
    let unused = format!(
        "UPDATE staff.assignment_right SET last_used_at = now() - interval '91 days' \
         WHERE person_id = '{other}'"
    );
    s.world.arrange(&unused);
    s.world.module.follow_time(&mut context).await.unwrap();
    s.world.arrange(&format!(
        "UPDATE staff.assignment_right SET noticed_at = now() - interval '15 days' \
         WHERE person_id = '{other}'"
    ));
    s.world
        .arrange(&format!("SELECT staff.act('{other}', ARRAY['{REQUEST}'])"));
    s.world.arrange(&unused);
    s.world.module.follow_time(&mut context).await.unwrap();
    assert!(held(&s.world, s.engineers.1.id, REQUEST));
    let back =
        format!("UPDATE staff.assignment_right SET ended_at = NULL WHERE person_id = '{who}'");
    refused_with(as_owner(&s.world, &back), "WC003", "a right only is used");
}

fn tool(address: &str, key: Base64) -> PutClientRequest {
    PutClientRequest {
        client_id: None,
        name: Code::parse("studio").unwrap(),
        redirect_addresses: vec![WebAddress::parse(address).unwrap()],
        groups: vec![StaffGroup::Cell],
        public_key: key,
        etag: None,
    }
}

// Verifies: STF-021, STF-027.
#[tokio::test]
async fn a_tool_is_registered_with_exact_addresses_and_two_signatures() {
    let (world, a, b) = open().await;
    role(&world, (&a, &b), "viewer", &["wallet.staff.view"]).await;
    let key = base64(&Key::new("tool").public());
    let put = |request: PutClientRequest| {
        let admitted = world.by::<op::PutClient>(a.id, Some(b.id));
        (admitted, request)
    };
    let address = "https://studio.wallet.example/callback";
    let (admitted, request) = put(tool(address, key.clone()));
    let first = change!(world, put_client, admitted, request).unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.client"), "0");
    let change_id = newest(&world, "staff.PutClient");
    signed_by(&world, change_id, &a, &b).await;
    waited(&world);
    let (admitted, request) = put(tool(address, key.clone()));
    let second = change!(world, put_client, admitted, request).unwrap();
    assert_eq!(second.client.id, first.client.id);
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.client"), "1");
    for wrong in [
        "https://*.wallet.example/callback",
        "https://studio.wallet.example/callback?next=x",
        "https://user@studio.wallet.example/callback",
    ] {
        let mut request = tool(wrong, key.clone());
        request.name = Code::parse("other").unwrap();
        let (admitted, request) = put(request);
        change!(world, put_client, admitted, request).unwrap();
        let change_id = newest(&world, "staff.PutClient");
        signed_by(&world, change_id, &a, &b).await;
        waited(&world);
        let mut request = tool(wrong, key.clone());
        request.name = Code::parse("other").unwrap();
        let (admitted, request) = put(request);
        let refused = why(change!(world, put_client, admitted, request));
        assert!(refused.contains("WLT-0002"), "{wrong}: {refused}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.client"), "1");
}

// Verifies: STF-040.
#[tokio::test]
async fn the_reason_of_an_access_is_stored_sealed_and_signed_as_a_keyed_hash() {
    let s = staffed().await;
    let id = s.request("day.repeat", None).await.unwrap();
    let clear = "SELECT position(convert_to('day_not_closed', 'UTF8') IN reason_sealed || \
                 reason_hash) FROM staff.emergency";
    assert_eq!(s.world.db.ask(clear), "0");
    let signed = "SELECT position(convert_to('day_not_closed', 'UTF8') IN content) + position(\
                  convert_to(encode(sha256(convert_to('day_not_closed', 'UTF8')), 'hex'), \
                  'UTF8') IN content) FROM staff.change WHERE op = 'staff.ApproveEmergency'";
    assert_eq!(s.world.db.ask(signed), "0");
    let hash = "SELECT count(*) FROM staff.change AS c, staff.emergency AS e WHERE c.id = e.id \
                AND position(convert_to(encode(e.reason_hash, 'hex'), 'UTF8') IN c.content) > 0";
    assert_eq!(s.world.db.ask(hash), "1");
    let other = "UPDATE staff.emergency SET reason_hash = sha256('x')";
    refused_with(
        as_owner(&s.world, other),
        "WC003",
        "an access cannot change so",
    );
    // The reason is read again where the access is shown.
    let request = staff::ListEmergenciesRequest {
        page_size: None,
        page_token: None,
    };
    let admitted = s.world.by::<op::ListEmergencies>(s.engineers.0.id, None);
    let module = std::sync::Arc::new(s.world.module.clone());
    let mut context = s.world.context();
    let listed = {
        use staff::StaffApi as _;
        module
            .list_emergencies(&mut context, &admitted, request)
            .await
    };
    let listed = listed.unwrap().emergencies;
    assert_eq!(listed[0].id, id);
    assert_eq!(listed[0].reason_code.as_str(), "day_not_closed");
}

impl Staffed {
    /// What `ListEmergencies` shows to this person.
    async fn listed(&self, who: StaffId) -> Vec<staff::StaffEmergency> {
        use staff::StaffApi as _;
        let request = staff::ListEmergenciesRequest {
            page_size: None,
            page_token: None,
        };
        let admitted = self.world.by::<op::ListEmergencies>(who, None);
        let module = std::sync::Arc::new(self.world.module.clone());
        let mut context = self.world.context();
        let listed = module.list_emergencies(&mut context, &admitted, request);
        listed.await.unwrap().emergencies
    }
}

// Verifies: STF-040.
#[tokio::test]
async fn the_steps_of_an_access_are_added_rows_that_never_change() {
    let s = staffed().await;
    let id = s.approved().await;
    let officers = (s.officers.0.id, s.officers.1.id);
    assert_eq!(s.check(&id, officers, true).await, "done");
    s.world.arrange(
        "ALTER TABLE staff.emergency DISABLE TRIGGER guard_emergency; \
         UPDATE staff.emergency SET from_at = from_at - interval '3 hours', \
             until_at = until_at - interval '3 hours'; \
         ALTER TABLE staff.emergency ENABLE ALWAYS TRIGGER guard_emergency",
    );
    let mut context = s.world.context();
    s.world.module.follow_time(&mut context).await.unwrap();
    let shown = s.listed(s.engineers.0.id).await;
    let mut steps: Vec<_> = shown[0]
        .steps
        .iter()
        .map(|step| format!("{}:{}", step.step.as_str(), step.outcome.as_str()))
        .collect();
    steps.sort();
    let wanted = ["checked:finding", "ended:ok", "requested:ok", "started:ok"];
    assert_eq!(steps, wanted);
    let other = "UPDATE staff.emergency_step SET outcome = 'ok'";
    let gone = "DELETE FROM staff.emergency_step";
    let added = "INSERT INTO staff.emergency_step (emergency_id, step, outcome, at) \
                 SELECT id, 'ended', 'ok', now() FROM staff.emergency";
    for statement in [other, gone, added] {
        refused_with(as_module(&s.world, statement), "42501", "emergency_step");
    }
    for statement in [other, gone] {
        refused_with(as_owner(&s.world, statement), "WC0", "");
    }
}

// Verifies: STF-042.
#[tokio::test]
async fn an_unchecked_access_is_shown_to_the_head_of_the_unit_and_to_no_other_head() {
    let s = staffed().await;
    let heads = (s.world.member("head"), s.world.member("elsewhere"));
    for head in [&heads.0, &heads.1] {
        s.world
            .grant(head.id, "unit_head", &["wallet.staff.review"]);
    }
    s.world.arrange(&format!(
        "UPDATE staff.person SET unit = 'v' WHERE id = '{}'",
        row(heads.1.id)
    ));
    let id = s.approved().await;
    let shown = s.listed(heads.0.id).await;
    assert_eq!(shown[0].id, id);
    assert!(shown[0].check_result.is_none());
    assert_eq!(s.listed(heads.1.id).await.len(), 0);
}
