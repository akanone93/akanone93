// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Held movements and screening cases: the second person, the person concerned, the late
//! answer and what a release covers.

use kit_contract::{Caller, Declared, Value, Wire};
use kit_ids::CaseId;
use risk::{Basis, RiskApi, RiskOutcome, RiskScreeningResult, op};

use crate::screening::{now_ms, update};
use crate::staff::{ANNA, BORIS, by, code, request, run};
use crate::world::{OTHER, PARTY, World, admitted, payment, rule, signed};

pub(crate) const PAYEE: &str = "pty_01m8qedc00e008000000000009";

pub(crate) fn hold_large() -> String {
    let when = r#"{"field":"amount","operator":"at_least","value":1000}"#;
    rule("large", when, r#""decision":"hold""#, 10)
}

fn uuid_bytes(text: &str) -> [u8; 16] {
    let digits: String = text.trim().chars().filter(|c| *c != '-').collect();
    u128::from_str_radix(&digits, 16).unwrap().to_be_bytes()
}

impl World {
    /// The ID and revision of the newest case of this kind.
    pub(crate) fn case_of(&self, kind: &str) -> (String, String) {
        let newest = format!("FROM risk.case_file WHERE kind = '{kind}' ORDER BY at DESC LIMIT 1");
        let id = self.db.ask(&format!("SELECT id {newest}"));
        let id = CaseId::from_bytes(uuid_bytes(&id)).unwrap().to_string();
        (id, self.db.ask(&format!("SELECT revision {newest}")))
    }

    pub(crate) async fn claim(&self, key: u32, kind: &str, who: &str) -> String {
        let (id, revision) = self.case_of(kind);
        let call = by::<op::AssignCase>(who, None, key);
        let body = request::<op::AssignCase>(
            serde_json::json!({"caseId":id,"etag":revision,"assignee":who}),
        );
        code(run!(self, assign_case, call, body))
    }

    /// Decides the newest case of the kind; `more` adds to the request.
    pub(crate) async fn decide_on(
        &self,
        key: u32,
        kind: &str,
        (who, second): (&str, Option<&str>),
        (step, result): (&str, &str),
        more: Value,
    ) -> String {
        let (id, revision) = self.case_of(kind);
        let call = by::<op::DecideCase>(who, second, key);
        let mut body = serde_json::json!({"caseId":id,"etag":revision,"reasonCode":"checked",
            "step":format!("RISK_DECIDE_STEP_{step}"),
            "result":format!("RISK_CASE_RESULT_{result}")});
        for (name, value) in more.as_object().into_iter().flatten() {
            body[name] = value.clone();
        }
        let body = request::<op::DecideCase>(body);
        code(run!(self, decide_case, call, body))
    }

    fn none() -> Value {
        serde_json::json!({})
    }

    pub(crate) fn link(&self, staff: &str, own: &str, related: &str) {
        self.tamper(&format!(
            "INSERT INTO risk.staff_link (staff, own_party, related) VALUES ('{staff}', '{own}',
             ARRAY['{related}']) ON CONFLICT (staff) DO UPDATE SET own_party = excluded.own_party,
             related = excluded.related"
        ));
    }

    fn limit(&self, limit: Option<i64>) {
        self.around.settings.lock().unwrap().release_limit = limit;
    }
}

// Verifies: RSK-093, RSK-092. Example: RSK-092/a.
#[tokio::test]
async fn a_release_above_the_limit_or_without_one_takes_two_persons() {
    let world = World::new(&[hold_large()]).await;
    let alone = "UPDATE risk.case_file SET state = 'decided', result = 'release',
        proposed_by = NULL, decided_by = assigned_to
        WHERE kind = 'held_movement' AND state <> 'decided'";
    for (movement, limit, amount) in [(1, Some(3_000), 5_000), (2, None, 1_000)] {
        world.limit(limit);
        let held = world
            .outcome(movement, &payment(movement, amount, PAYEE))
            .await;
        assert_eq!(held, RiskOutcome::Hold);
        let key = movement * 10;
        assert_eq!(world.claim(key, "held_movement", ANNA).await, "done");
        let release = ("DECIDE", "RELEASE");
        let none = World::none();
        let one = world.decide_on(
            key + 1,
            "held_movement",
            (ANNA, None),
            release,
            none.clone(),
        );
        assert_ne!(one.await, "done");
        // The database refuses it too, and one name written twice.
        world.denied(alone, "WC003", "this case is not decided so");
        let twice = alone.replace("proposed_by = NULL", "proposed_by = assigned_to");
        world.denied(&twice, "WC003", "this case is not decided so");
        let raised = "UPDATE risk.case_file SET release_limit = 1000000 WHERE state <> 'decided'";
        world.denied(raised, "WC003", "a decided case stays");
        let two = world.decide_on(key + 2, "held_movement", (ANNA, Some(BORIS)), release, none);
        assert_eq!(two.await, "done");
    }
    let released = "SELECT count(*) FROM risk.case_file WHERE result = 'release'";
    assert_eq!(world.db.ask(released), "2");
}

// Verifies: RSK-093.
#[tokio::test]
async fn a_release_up_to_the_limit_is_by_one_person() {
    let world = World::new(&[hold_large()]).await;
    world.limit(Some(5_000));
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    assert_eq!(world.claim(1, "held_movement", ANNA).await, "done");
    let one = world.decide_on(
        2,
        "held_movement",
        (ANNA, None),
        ("DECIDE", "RELEASE"),
        World::none(),
    );
    assert_eq!(one.await, "done");
}

// Verifies: RSK-092, RSK-093.
#[tokio::test]
async fn the_person_concerned_neither_claims_nor_co_signs() {
    let world = World::new(&[hold_large()]).await;
    world.limit(Some(1_000));
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    world.link(ANNA, PARTY, OTHER);
    // Their own case does not exist for them.
    assert!(
        world
            .claim(1, "held_movement", ANNA)
            .await
            .contains("NOT_FOUND")
    );
    world.link(ANNA, OTHER, PAYEE);
    let relation = world.claim(2, "held_movement", ANNA).await;
    assert!(relation.contains("CONFLICT_OF_INTEREST"), "{relation}");
    let open = "SELECT state FROM risk.case_file";
    assert_eq!(world.db.ask(open), "open");
    world.link(ANNA, OTHER, "none");
    assert_eq!(world.claim(3, "held_movement", ANNA).await, "done");
    world.link(BORIS, PAYEE, "none");
    let release = ("DECIDE", "RELEASE");
    let two = world.decide_on(
        4,
        "held_movement",
        (ANNA, Some(BORIS)),
        release,
        World::none(),
    );
    assert_ne!(two.await, "done");
    let forced = format!(
        "UPDATE risk.case_file SET state = 'decided', result = 'release',
         proposed_by = assigned_to, decided_by = '{BORIS}'"
    );
    world.denied(&forced, "WC003", "this case is not decided so");
}

// Verifies: RSK-094. Example: RSK-094/a.
#[tokio::test]
async fn a_release_covers_what_was_known_and_nothing_newer() {
    let world = World::new(&[hold_large()]).await;
    world.limit(Some(9_000));
    let request = payment(1, 5_000, PAYEE);
    assert_eq!(world.outcome(1, &request).await, RiskOutcome::Hold);
    world.claim(1, "held_movement", ANNA).await;
    let release = ("DECIDE", "RELEASE");
    let done = world.decide_on(2, "held_movement", (ANNA, None), release, World::none());
    assert_eq!(done.await, "done");
    assert_eq!(world.outcome(2, &request).await, RiskOutcome::Allow);
    // Another movement of the same amount is not covered.
    assert_eq!(
        world.outcome(3, &payment(2, 5_000, PAYEE)).await,
        RiskOutcome::Hold
    );
    world.tamper(&format!(
        "INSERT INTO risk.list_entry (id, list, subject_kind, subject, state, reason_code, owner,
         confirm_by, starts_at, expires_at) VALUES (gen_random_uuid(), 'block', 'party', '{PAYEE}',
         'provisional', 'fraud', 'stf_1', now() + interval '1 day', now(),
         now() + interval '1 day')"
    ));
    assert_eq!(world.outcome(4, &request).await, RiskOutcome::Refuse);
}

// Verifies: RSK-065, RSK-066.
#[tokio::test]
async fn two_persons_decide_a_screening_to_a_match() {
    let world = World::new(&[]).await;
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    *world.around.entry.lock().unwrap() = vec!["Anna Smith".to_owned()];
    world.answers("Anna Smith", &[("e1", 1_000_000)]);
    assert_eq!(world.screen(2).await, RiskScreeningResult::Unclear);
    assert_eq!(world.claim(1, "screening", ANNA).await, "done");
    let found = ("DECIDE", "MATCH");
    let why = serde_json::json!({"noteRef":"nte_01m8qedc00e008000000000001"});
    let one = world.decide_on(2, "screening", (ANNA, None), found, why.clone());
    assert_ne!(one.await, "done");
    let two = world.decide_on(3, "screening", (ANNA, Some(BORIS)), found, why);
    assert_eq!(two.await, "done");
    assert_eq!(world.db.ask("SELECT state FROM risk.screening"), "match");
    assert_eq!(world.db.ask("SELECT rating FROM risk.rating"), "prohibited");
    let mut ctx = world.context();
    world.module.keep_up(&mut ctx).await.unwrap();
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(
        *world.around.restricted.lock().unwrap(),
        vec![PAYEE.to_owned()]
    );
}

// Verifies: RSK-061, RSK-065.
#[tokio::test]
async fn a_false_match_is_remembered_for_the_same_person_and_entry() {
    let world = World::new(&[]).await;
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    *world.around.entry.lock().unwrap() = vec!["Anna Smith".to_owned()];
    world.answers("Anna Smith", &[("e1", 1_000_000), ("e2", 1_000_000)]);
    assert_eq!(world.screen(2).await, RiskScreeningResult::Unclear);
    world.claim(1, "screening", ANNA).await;
    let remember = serde_json::json!({"rememberFalseMatch": true});
    let other = ("DECIDE", "NO_MATCH");
    let two = world.decide_on(2, "screening", (ANNA, Some(BORIS)), other, remember);
    assert_eq!(two.await, "done");
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.clearance"), "2");
    assert_eq!(world.screen(3).await, RiskScreeningResult::Clear);
    world.answers("Anna Smith", &[("e3", 1_000_000)]);
    assert_eq!(world.screen(4).await, RiskScreeningResult::Unclear);
}

fn abroad() -> Value {
    let mut request = payment(7, 100, PAYEE);
    request["destinationCountry"] = "DE".into();
    request
}

impl World {
    async fn answer_late(&self, key: u32) -> String {
        let id = self
            .db
            .ask("SELECT id FROM risk.screening ORDER BY at DESC LIMIT 1");
        let call = admitted::<op::ReceiveScreeningResult>(Caller::Connector, key, &[]);
        let body = serde_json::json!({"screeningId":id,"listVersions":["un.v2"],"hits":[]});
        let body = <op::ReceiveScreeningResult as Declared>::Request::accept(body).unwrap();
        code(run!(self, receive_screening_result, call, body))
    }
}

// Verifies: RSK-062, RSK-063.
#[tokio::test]
async fn an_unclear_screening_bars_release_until_a_late_answer_clears_it() {
    let world = World::new(&[]).await;
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    assert_eq!(world.screen(2).await, RiskScreeningResult::Unclear);
    assert_eq!(world.outcome(3, &abroad()).await, RiskOutcome::Hold);
    world.claim(1, "held_movement", ANNA).await;
    let release = ("DECIDE", "RELEASE");
    let early = world.decide_on(
        2,
        "held_movement",
        (ANNA, Some(BORIS)),
        release,
        World::none(),
    );
    let early = early.await;
    assert!(early.contains("SCREENING_NOT_CLEAR"), "{early}");
    world.answers("Anna Smith", &[]);
    assert_eq!(world.answer_late(4).await, "done");
    let case = "SELECT result || ' ' || decided_by FROM risk.case_file
        WHERE kind = 'held_movement'";
    assert_eq!(world.db.ask(case), "release system");
    assert_eq!(world.outcome(5, &abroad()).await, RiskOutcome::Allow);
}

// Verifies: RSK-040.
#[tokio::test]
async fn the_owner_of_an_ending_entry_is_told_once() {
    let world = World::new(&[]).await;
    world.tamper(&format!(
        "INSERT INTO risk.list_entry (id, list, subject_kind, subject, state, reason_code, owner,
         confirmed_by, confirm_by, starts_at, expires_at) VALUES (gen_random_uuid(), 'block',
         'party', '{PAYEE}', 'active', 'fraud', 'stf_1', 'stf_2', now(),
         now() - interval '700 days', now() + interval '1 day')"
    ));
    let mut ctx = world.context();
    world.module.keep_up(&mut ctx).await.unwrap();
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(*world.around.told.lock().unwrap(), vec!["stf_1".to_owned()]);
}

// Verifies: RSK-020.
#[tokio::test]
async fn a_rule_that_refuses_everything_of_a_type_is_refused() {
    let world = World::new(&[]).await;
    let mut ctx = world.context();
    for when in [
        r#"{"field":"amount","operator":"at_least","value":0}"#,
        r#"{"not":{"field":"device_age","operator":"known"}}"#,
    ] {
        let all = rule("all", when, r#""decision":"refuse""#, 10)
            .replace(r#""runs""#, r#""types":["cash_out"],"runs""#);
        let release = signed(2, &[all], Basis::Urgent("attack".to_owned()));
        let found = code(world.module.adopt(&mut ctx, release).await);
        assert!(found.contains("RULE_SET_INVALID"), "{found}");
    }
}

/// A payment to another country, which needs a screening.
fn elsewhere(movement: u32, amount: i64) -> Value {
    let mut request = payment(movement, amount, PAYEE);
    request["destinationCountry"] = "DE".into();
    request
}

// Verifies: RSK-063, RSK-094.
#[tokio::test]
async fn the_system_releases_only_what_the_screening_alone_held() {
    let world = World::new(&[hold_large()]).await;
    // Held by the screening and by a rule; by the screening alone, twice.
    for (key, movement, amount) in [(1, 1, 5_000), (2, 2, 100), (3, 3, 100)] {
        let held = world.outcome(key, &elsewhere(movement, amount)).await;
        assert_eq!(held, RiskOutcome::Hold);
    }
    // Later the third one is also held for what the person is suspected of.
    world.tamper(&format!(
        "INSERT INTO risk.case_file (id, kind, subject, party, state, result, proposed_by,
         decided_by, note_ref, evidence, way, due_at) VALUES (gen_random_uuid(), 'aml', 'x',
         '{PARTY}', 'decided', 'suspicion', 'stf_1', 'stf_2', 'n', ARRAY['e'],
         'hold_each_payment', now())"
    ));
    assert_eq!(
        world.outcome(4, &elsewhere(3, 100)).await,
        RiskOutcome::Hold
    );
    world.tamper(
        "INSERT INTO risk.screening (id, subject, cause, movement, state)
         SELECT gen_random_uuid(), 'x', 'payment', subject, 'clear' FROM risk.case_file
         WHERE kind = 'held_movement'",
    );
    let release = |movement: u32| {
        format!(
            "UPDATE risk.case_file SET state = 'decided', result = 'release',
             decided_by = 'system'
             WHERE subject = 'mov_01m8qedc00e0080000000{movement:05}'"
        )
    };
    let text = "time and screening decide only what they may";
    world.denied(&release(1), "WC003", text);
    world.denied(&release(3), "WC003", text);
    world.allowed(&release(2));
}
