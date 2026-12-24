// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What follows later: daily runs, the entries of a suspicion, a confirmed match to its end
//! and an answer of the screening that arrives late.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Refusal, Value};
use risk::{RiskApi, RiskError, RiskOutcome, op};

use crate::faults::{PAYEE, hold_large};
use crate::monitoring::watch;
use crate::screening::{now_ms, update};
use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{PARTY, World, admitted, payment};

fn abroad(movement: u32, amount: i64) -> Value {
    let mut request = payment(movement, amount, PAYEE);
    request["destinationCountry"] = "DE".into();
    request
}

// Verifies: RSK-080, RSK-081.
#[tokio::test]
async fn a_daily_rule_raises_its_alert_once() {
    let daily = watch("mule").replace(r#""runs":"hourly""#, r#""runs":"daily""#);
    let world = World::new(&[daily]).await;
    world.arrived(1, PARTY, 50).await;
    world.upkeep().await;
    world.upkeep().await;
    let alerts = "SELECT count(*) || ' ' || count(DISTINCT case_id) FROM risk.alert";
    assert_eq!(world.db.ask(alerts), "1 1");
    let claimed = "SELECT count(*) FROM risk.completed WHERE daily_at IS NOT NULL";
    assert_eq!(world.db.ask(claimed), "1");
}

// Verifies: RSK-086.
#[tokio::test]
async fn the_entries_of_a_suspicion_act_and_are_there_once() {
    let world = World::new(&[watch("mule")]).await;
    world.arrived(1, PARTY, 3).await;
    world.upkeep().await;
    assert_eq!(world.claim(1, "aml", ANNA).await, "done");
    let more = serde_json::json!({"noteRef":"nte_01m8qedc00e008000000000001",
        "evidence":["mov_1"],"suspicionWay":"RISK_SUSPICION_WAY_GO_ON",
        "measures":["RISK_MEASURE_BLOCK_ENTRY","RISK_MEASURE_WATCH_ENTRY"]});
    let call = |etag: String| {
        let mut body = serde_json::json!({"caseId":world.case_of("aml").0,"etag":etag,
            "reasonCode":"checked","step":"RISK_DECIDE_STEP_DECIDE",
            "result":"RISK_CASE_RESULT_SUSPICION"});
        for (name, value) in more.as_object().into_iter().flatten() {
            body[name] = value.clone();
        }
        request::<op::DecideCase>(body)
    };
    // The repeat is the same request, with the revision that the first one named.
    let body = call(world.case_of("aml").1);
    for _ in 0..2 {
        let two = by::<op::DecideCase>(ANNA, Some(BORIS), 2);
        assert_eq!(code(run!(world, decide_case, two, body.clone())), "done");
    }
    let entries = "SELECT string_agg(list || ':' || state, ',' ORDER BY list)
        FROM risk.list_entry";
    assert_eq!(world.db.ask(entries), "block:active,watch:active");
    let paid = world.outcome(5, &payment(5, 100, PAYEE)).await;
    assert_eq!(paid, RiskOutcome::Refuse);
}

impl World {
    /// An unclear screening of the payee, claimed by Anna.
    async fn unclear_payee(&self) {
        self.screen(1).await;
        assert_eq!(self.claim(2, "screening", ANNA).await, "done");
    }

    async fn matched(&self, key: u32, second: Option<&str>, note: bool) -> String {
        let more = if note {
            serde_json::json!({"noteRef":"nte_01m8qedc00e008000000000001"})
        } else {
            serde_json::json!({})
        };
        let step = ("DECIDE", "MATCH");
        self.decide_on(key, "screening", (ANNA, second), step, more)
            .await
    }

    async fn lowered(&self, key: u32) -> String {
        let call = by::<op::SetRating>(CARA, Some(BORIS), key);
        let body = request::<op::SetRating>(serde_json::json!({"partyId":PAYEE,
            "action":"RISK_RATING_ACTION_LOWER","rating":"RISK_RATING_LOW",
            "reasonCode":"false_match"}));
        code(run!(self, set_rating, call, body))
    }

    async fn reports(&self, state: Option<&str>) -> usize {
        let ask = Ask::new(
            <op::ListSuspicionReports as Declared>::OPERATION,
            Caller::Staff,
        );
        let call = ask.unwrap().call().unwrap();
        let call = Admitted::<op::ListSuspicionReports>::check(&call).unwrap();
        let mut body = serde_json::json!({});
        if let Some(state) = state {
            body["state"] = format!("RISK_SUSPICION_STATE_{state}").into();
        }
        let body = request::<op::ListSuspicionReports>(body);
        let mut ctx = self.context();
        let found: Result<_, Refusal<RiskError>> = self
            .module
            .list_suspicion_reports(&mut ctx, &call, body)
            .await;
        found.unwrap().reports.len()
    }
}

// Verifies: RSK-065, RSK-066, RSK-083. Example: RSK-066/a.
#[tokio::test]
async fn a_confirmed_match_is_followed_to_its_end() {
    let world = World::new(&[]).await;
    world.unclear_payee().await;
    let alone = world.matched(3, None, true).await;
    assert_ne!(alone, "done");
    let unexplained = world.matched(4, Some(BORIS), false).await;
    assert!(unexplained.contains("REASONING_MISSING"), "{unexplained}");
    assert_eq!(world.matched(5, Some(BORIS), true).await, "done");
    let rating = "SELECT rating || ' ' || set_by FROM risk.rating";
    assert_eq!(world.db.ask(rating), "prohibited screening");
    let report = "SELECT state || ' ' || array_to_string(grounds, ',') || ' ' ||
        array_to_string(parties, ',') FROM risk.suspicion_report";
    let wanted = format!("prepared screening_match {PAYEE}");
    assert_eq!(world.db.ask(report), wanted);
    world.upkeep().await;
    world.upkeep().await;
    assert_eq!(*world.around.restricted.lock().unwrap(), vec![PAYEE]);
    // Money to the party is held; the party sends none.
    let incoming = world.outcome(6, &payment(6, 100, PAYEE)).await;
    assert_eq!(incoming, RiskOutcome::Hold);
    let mut own = payment(8, 100, PARTY);
    own["partyId"] = PAYEE.into();
    assert_eq!(world.outcome(7, &own).await, RiskOutcome::Refuse);
    // The report is for the holders of its right, and not for one concerned.
    assert_eq!(world.reports(None).await, 1);
    assert_eq!(world.reports(Some("APPROVED")).await, 0);
    let ask = Ask::new(
        <op::ListSuspicionReports as Declared>::OPERATION,
        Caller::System,
    );
    assert!(ask.is_none());
    let me = kit_contract::testing::STAFF;
    world.link(me, PAYEE, "none");
    assert_eq!(world.reports(None).await, 0);
    world.link(me, "none", PAYEE);
    assert_eq!(world.reports(None).await, 0);
    world.link(me, "none", "none");
    // It proves wrong: two other persons restore the rating.
    assert_eq!(world.lowered(8).await, "done");
    assert_eq!(world.db.ask(rating), "low staff");
}

// Verifies: RSK-066.
#[tokio::test]
async fn a_match_lifted_before_the_restriction_restricts_nothing() {
    let world = World::new(&[]).await;
    world.unclear_payee().await;
    assert_eq!(world.matched(3, Some(BORIS), true).await, "done");
    assert_eq!(world.lowered(4).await, "done");
    world.upkeep().await;
    assert_eq!(
        *world.around.restricted.lock().unwrap(),
        Vec::<String>::new()
    );
}

/// `risk.ReceiveScreeningResult` without a hit, for the screening of the payment.
async fn late(world: &World, key: u32) -> String {
    let id = world.db.ask("SELECT id FROM risk.screening LIMIT 1");
    let call = admitted::<op::ReceiveScreeningResult>(Caller::Connector, key, &[]);
    let body = serde_json::json!({"screeningId":id,"listVersions":["un.v2"],"hits":[]});
    let body = request::<op::ReceiveScreeningResult>(body);
    code(run!(world, receive_screening_result, call, body))
}

/// A payment abroad that is held, its screening unanswered; then the answer is ready.
async fn unanswered(world: &World, amount: i64) {
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    world.screen(2).await;
    let held = world.outcome(3, &abroad(7, amount)).await;
    assert_eq!(held, RiskOutcome::Hold);
    world.answers("Anna Smith", &[]);
}

const RELEASED: &str = "SELECT count(*) FROM risk.kit_outbox
    WHERE kind LIKE 'risk.movementReleased%'";

// Verifies: RSK-063. Example: RSK-063/a.
#[tokio::test]
async fn a_late_clear_answer_releases_once_what_only_the_screening_held() {
    let world = World::new(&[hold_large()]).await;
    unanswered(&world, 100).await;
    let receive = <op::ReceiveScreeningResult as Declared>::OPERATION;
    assert!(Ask::new(receive, Caller::Staff).is_none());
    assert!(Ask::new(receive, Caller::System).is_none());
    assert_eq!(late(&world, 4).await, "done");
    assert_eq!(late(&world, 4).await, "done");
    assert_eq!(late(&world, 5).await, "done");
    let decided = "SELECT state || ' ' || result || ' ' || decided_by || ' ' || reason_code
        FROM risk.case_file WHERE kind = 'held_movement'";
    assert_eq!(
        world.db.ask(decided),
        "decided release system late_screening"
    );
    assert_eq!(world.db.ask(RELEASED), "1");
    let again = world.outcome(6, &abroad(7, 100)).await;
    assert_eq!(again, RiskOutcome::Allow);
}

// Verifies: RSK-063, RSK-094.
#[tokio::test]
async fn a_late_answer_releases_nothing_that_a_person_must_see() {
    // Held by a rule as well.
    let ruled = World::new(&[hold_large()]).await;
    unanswered(&ruled, 5_000).await;
    // Held as well for what the person is suspected of, without any rule.
    let listed = World::new(&[]).await;
    listed.tamper(&format!(
        "INSERT INTO risk.case_file (id, kind, subject, party, state, result, proposed_by,
         decided_by, note_ref, evidence, way, due_at) VALUES (gen_random_uuid(), 'aml', 'x',
         '{PARTY}', 'decided', 'suspicion', 'stf_1', 'stf_2', 'n', ARRAY['e'],
         'hold_each_payment', now())"
    ));
    unanswered(&listed, 100).await;
    for world in [ruled, listed] {
        assert_eq!(late(&world, 4).await, "done");
        let state = "SELECT state FROM risk.screening";
        assert_eq!(world.db.ask(state), "clear");
        let open = "SELECT state FROM risk.case_file WHERE kind = 'held_movement'";
        assert_eq!(world.db.ask(open), "open");
        assert_eq!(world.db.ask(RELEASED), "0");
    }
}
