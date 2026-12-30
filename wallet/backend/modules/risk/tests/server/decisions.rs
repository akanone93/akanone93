// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Decisions, rules and the own protection.

use kit_contract::{Caller, Declared, Halt, Module, Value, Wire};
use risk::{
    GetRuleQualityRequest, RiskApi, RiskCustomerClass, RiskError, RiskOutcome, RuleSet, op,
};

use crate::world::{OTHER, PARTY, World, admitted, catalog, payment, rule};

const HOLD: &str = r#""decision":"hold""#;

fn big() -> String {
    rule(
        "big",
        r#"{"field":"amount","operator":"at_least","value":5000}"#,
        HOLD,
        500,
    )
}

// Verifies: RSK-004, RSK-005, RSK-003.
// Example: RSK-005/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_is_counted_once_and_tells_no_reason() {
    let world = World::new(&[big()]).await;
    let request = payment(1, 9_000, OTHER);
    let (first, second) = tokio::join!(world.decide(1, &request), world.decide(1, &request));
    assert_eq!(first, second);
    assert_eq!(first.decision, RiskOutcome::Hold);
    assert_eq!(first.customer_class, RiskCustomerClass::Review);
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.decision"), "1");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM risk.signal_entry WHERE code = 'out'"),
        "1"
    );
    assert!(!first.write().to_string().contains("big"));

    // The same key with other content.
    let other = <op::Decide as Declared>::Request::accept(payment(2, 1, OTHER)).unwrap();
    let mut ctx = world.context();
    let admitted_again = admitted::<op::Decide>(Caller::System, 1, &[]);
    let refused = world
        .module
        .decide(&mut ctx, &admitted_again, other)
        .await
        .unwrap_err();
    assert!(format!("{refused:?}").contains("WLT-0007"), "{refused:?}");

    // Staff read the reason.
    let id = first.decision_id.unwrap();
    let request = <op::GetDecision as Declared>::Request::accept(
        serde_json::json!({ "decisionId": id.as_str() }),
    )
    .unwrap();
    let staff = admitted::<op::GetDecision>(Caller::Staff, 2, &[]);
    let record = world
        .module
        .get_decision(&mut ctx, &staff, request)
        .await
        .unwrap()
        .record;
    assert_eq!(record.reason_code.as_str(), "big");
    assert_eq!(record.matches.len(), 1);
}

// Verifies: RSK-006.
// Example: RSK-006/a.
#[tokio::test]
async fn a_preview_stores_nothing() {
    let world = World::new(&[big()]).await;
    let mut request = payment(1, 9_000, OTHER);
    request["preview"] = Value::from(true);
    for key in 0..5 {
        let answer = world.decide(key, &request).await;
        assert_eq!(answer.decision, RiskOutcome::Hold);
        assert_eq!(answer.decision_id, None);
    }
    let stored = "SELECT (SELECT count(*) FROM risk.decision) \
        + (SELECT count(*) FROM risk.signal_entry) + (SELECT count(*) FROM risk.request)";
    assert_eq!(world.db.ask(stored), "0");
}

// Verifies: RSK-002, RSK-050.
// Example: RSK-002/a.
// Example: RSK-050/a.
#[tokio::test]
async fn no_answer_in_time_is_never_a_yes() {
    let world = World::new(&[]).await;
    *world.around.score_after.lock().unwrap() = 500;
    world.around.settings.lock().unwrap().score_timeout_ms = 400;
    world.around.settings.lock().unwrap().decision_deadline_ms = 20;
    let request = <op::Decide as Declared>::Request::accept(payment(1, 9, OTHER)).unwrap();
    let mut ctx = world.context();
    let asked = admitted::<op::Decide>(Caller::System, 1, &[]);
    let end = world
        .module
        .decide(&mut ctx, &asked, request)
        .await
        .unwrap_err();
    assert!(
        matches!(end, Halt::Module(RiskError::DecisionNotAvailable)),
        "{end:?}"
    );
    assert_eq!(world.module.missed_decisions(), 1);
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.decision"), "0");

    // A late score alone does not stop the decision.
    world.around.settings.lock().unwrap().score_timeout_ms = 1;
    world.around.settings.lock().unwrap().decision_deadline_ms = 20_000;
    assert_eq!(
        world.outcome(2, &payment(1, 9, OTHER)).await,
        RiskOutcome::Allow
    );
    let record = world.db.ask("SELECT record FROM risk.decision");
    assert!(record.contains("RISK_SCORE_STATE_LATE"), "{record}");
}

// Verifies: RSK-021, RSK-022, RSK-024.
// Example: RSK-021/a.
// Example: RSK-022/a.
// Example: RSK-024/a.
#[tokio::test]
async fn the_strictest_rule_wins_and_unknown_is_not_a_match() {
    let any = r#"{"field":"kind","operator":"is","value":"payment"}"#;
    let silent = rule(
        "quiet",
        r#"{"field":"amount","operator":"above","value":0}"#,
        r#""decision":"refuse""#,
        999,
    )
    .replace("\"active\"", "\"silent\"");
    let scored = rule(
        "scored",
        r#"{"field":"score","operator":"at_least","value":800}"#,
        r#""decision":"refuse""#,
        800,
    );
    let rules = [
        rule(
            "ask",
            any,
            r#""decision":"challenge","approval_level":"approve_plus""#,
            900,
        ),
        rule("low", any, HOLD, 10),
        rule("high", any, HOLD, 500),
        silent,
        scored,
    ];
    let world = World::new(&rules).await;
    assert_eq!(
        world.outcome(1, &payment(1, 9_000, OTHER)).await,
        RiskOutcome::Hold
    );
    let matched = "SELECT reason_code FROM risk.decision";
    assert_eq!(world.db.ask(matched), "high");
    let record = world.db.ask("SELECT record FROM risk.decision");
    assert!(
        record.contains("quiet") && !record.contains("scored"),
        "{record}"
    );
}

// Verifies: RSK-020.
// Example: RSK-020/a.
#[test]
fn a_rule_that_is_not_plain_data_is_refused() {
    let deep = r#"{"not":{"not":{"not":{"not":{"field":"amount","operator":"known"}}}}}"#;
    let never = r#"{"all":[{"field":"amount","operator":"below","value":5},
        {"field":"amount","operator":"above","value":9}]}"#;
    let whens = [
        r#""amount > 5000 && hour < 6""#,
        r#"{"script":"true"}"#,
        deep,
        never,
        r#"{"field":"name","operator":"known"}"#,
        r#"{"field":"signal@1h","operator":"known"}"#,
        r#"{"field":"out_sum@2h","operator":"known"}"#,
        r#"{"field":"amount","operator":"matches","value":1}"#,
        r#"{"field":"amount","operator":"at_least","value":{"threshold":"none"}}"#,
        r#"{"field":"score","operator":"above","value":1001}"#,
        r#"{"field":"type","operator":"in","value":[]}"#,
        r#"{"field":"amount","operator":"at_least","value":1.5}"#,
    ];
    for when in whens {
        let text = format!("[{}]", rule("bad", when, HOLD, 1));
        let fault = RuleSet::read(1, &text, "[]", &catalog()).unwrap_err();
        assert_eq!(fault.rule, "bad", "{when}");
    }
    // Refusing every payment, an unknown warning, and replacing a mandatory rule.
    let all = r#"{"field":"kind","operator":"is","value":"payment"}"#;
    let refuse_all = format!("[{}]", rule("all", all, r#""decision":"refuse""#, 1));
    assert!(RuleSet::read(1, &refuse_all, "[]", &catalog()).is_err());
    let warned = r#""decision":"challenge","warning":"made_up""#;
    assert!(
        RuleSet::read(
            1,
            &format!("[{}]", rule("w", all, warned, 1)),
            "[]",
            &catalog()
        )
        .is_err()
    );
    let one = format!("[{}]", rule("law", all, HOLD, 1));
    assert!(RuleSet::read(1, &one, &one, &catalog()).is_err());
    let set = format!("[{}]", big());
    assert!(RuleSet::read(1, &set, "[]", &catalog()).is_ok());
}

fn protect(body: &str) -> <op::SetProtection as Declared>::Request {
    let text = format!(r#"{{"partyId":"{PARTY}",{body}}}"#);
    <op::SetProtection as Declared>::Request::accept(serde_json::from_str(&text).unwrap()).unwrap()
}

async fn set_protection(world: &World, key: u32, body: &str) -> Result<(), String> {
    let asked = admitted::<op::SetProtection>(Caller::System, key, &[]);
    let request = protect(body);
    let mut ctx = world.context();
    ctx.transaction_boxed(kit_db::Cause::operation("risk.SetProtection"), |tx| {
        let (asked, request) = (&asked, request.clone());
        Box::pin(async move {
            let done = world.module.set_protection(tx, asked, request).await;
            Ok::<_, kit_db::DbError>(done.map(drop).map_err(|e| format!("{e:?}")))
        })
    })
    .await
    .unwrap()
}

// Verifies: RSK-008, RSK-009.
// Example: RSK-009/a.
#[tokio::test]
async fn a_stop_acts_at_once_and_ends_only_with_evidence() {
    let world = World::new(&[]).await;
    set_protection(&world, 1, r#""stop":true"#).await.unwrap();
    let answer = world.decide(2, &payment(1, 9, OTHER)).await;
    assert_eq!(answer.decision, RiskOutcome::Refuse);
    assert_eq!(answer.customer_class, RiskCustomerClass::OwnStop);

    let missing = set_protection(&world, 3, r#""stop":false"#)
        .await
        .unwrap_err();
    assert!(missing.contains("WLT-1713"), "{missing}");
    let signed = r#""stop":false,"evidence":[{"content":"eyJ9","evidence":"Z29vZA=="}]"#;
    set_protection(&world, 4, signed).await.unwrap();
    assert_eq!(
        world.outcome(5, &payment(2, 9, OTHER)).await,
        RiskOutcome::Allow
    );
    // The same evidence does not open a later stop.
    set_protection(&world, 6, r#""stop":true"#).await.unwrap();
    let replayed = set_protection(&world, 7, signed).await.unwrap_err();
    assert!(replayed.contains("WLT-1713"), "{replayed}");
}

// Verifies: RSK-007, RSK-016.
// Example: RSK-007/a.
// Example: RSK-016/a.
#[tokio::test]
async fn a_challenge_is_met_only_by_all_it_asks_for() {
    let ask = r#""decision":"challenge","approval_level":"approve_plus","warning":"remote_access""#;
    let remote = r#"{"field":"remote_control","operator":"is_not","value":"yes"}"#;
    let rules = [
        rule(
            "ask",
            r#"{"field":"amount","operator":"above","value":0}"#,
            ask,
            1,
        ),
        rule("hinted", remote, r#""decision":"refuse""#, 2),
    ];
    let world = World::new(&rules).await;
    let mut request = payment(1, 9, OTHER);
    request["approvalLevel"] = Value::from("approve_plus");
    // A phone that reports `no` says nothing.
    request["remoteControl"] = Value::from("RISK_HINT_NO");
    let answer = world.decide(1, &request).await;
    let missing = answer.challenge.unwrap();
    assert_eq!(missing.approval_level, None);
    assert_eq!(missing.warning.unwrap().as_str(), "remote_access");

    let said = <op::RecordWarningAnswer as Declared>::Request::accept(serde_json::json!({
        "partyId": PARTY, "quoteId": "qte_01m8qedc00e008000000000001",
        "warning": "remote_access", "answer": "RISK_WARNING_ANSWER_GOES_ON",
        "pass": "cGFzcw=="
    }))
    .unwrap();
    let asked = admitted::<op::RecordWarningAnswer>(Caller::System, 2, &[]);
    let mut ctx = world.context();
    ctx.transaction_boxed(kit_db::Cause::operation("risk.RecordWarningAnswer"), |tx| {
        let (world, asked, said) = (&world, &asked, said.clone());
        Box::pin(async move {
            world
                .module
                .record_warning_answer(tx, asked, said)
                .await
                .unwrap();
            Ok::<_, kit_db::DbError>(())
        })
    })
    .await
    .unwrap();
    assert_eq!(world.outcome(3, &request).await, RiskOutcome::Allow);
}

// Verifies: RSK-101, RSK-100.
// Example: RSK-101/a.
#[tokio::test]
async fn a_member_of_staff_who_acts_on_a_linked_person_is_refused_and_a_case_insider_opens() {
    let world = World::new(&[]).await;
    let person = kit_contract::testing::STAFF;
    world.allowed(&format!(
        "INSERT INTO risk.staff_link (staff, own_party) VALUES ('{person}', '{OTHER}')"
    ));
    let act = |who: &str, key: u32| -> Value {
        serde_json::from_str(&format!(
            r#"{{"kind":"RISK_DECISION_KIND_STAFF_ACTION","staffId":"{person}",
            "subjectId":"{who}","startedBy":"RISK_STARTED_BY_PERSON"}}"#
        ))
        .unwrap_or_else(|error| panic!("{key}: {error}"))
    };
    // Only `operations` asks this kind, and it asks no other (§4.1).
    let other = world.ask(Module::Movement, 4, &act(PARTY, 4)).await;
    assert!(other.is_err());
    let other = world
        .ask(Module::Operations, 5, &payment(5, 100, OTHER))
        .await;
    assert!(other.is_err());
    assert_eq!(world.outcome(1, &act(PARTY, 1)).await, RiskOutcome::Allow);
    let cases = "SELECT count(*) FROM risk.case_file WHERE kind = 'insider'";
    assert_eq!(world.db.ask(cases), "0");
    assert_eq!(world.outcome(2, &act(OTHER, 2)).await, RiskOutcome::Refuse);
    assert_eq!(world.outcome(3, &act(OTHER, 3)).await, RiskOutcome::Refuse);
    assert_eq!(world.db.ask(cases), "1");
}

// Verifies: RSK-102, RSK-103.
#[tokio::test]
async fn the_report_of_a_rule_shows_its_hits_their_results_and_a_rule_due_for_review() {
    let when = r#"{"all":[{"field":"amount","operator":"at_least","value":1000}]}"#;
    let big = rule("big", when, r#""decision":"refuse""#, 10);
    let never = r#"{"all":[{"field":"amount","operator":"at_least","value":9000000}]}"#;
    let idle = rule("idle", never, r#""decision":"refuse""#, 10);
    let world = World::new(&[big, idle]).await;
    for (key, movement) in [(1, 1), (2, 2), (3, 3)] {
        world
            .decide(
                key,
                &payment(movement, 5_000, "pty_01m8qedc00e008000000000002"),
            )
            .await;
    }
    let close = |movement: u32, result: &str| {
        let subject = format!("mov_01m8qedc00e0080000000{movement:05}");
        world.allowed(&format!(
            "INSERT INTO risk.case_file (id, kind, subject, due_at) \
             VALUES (gen_random_uuid(), 'fraud', '{subject}', now())"
        ));
        world.allowed(&format!(
            "UPDATE risk.case_file SET state = 'decided', result = '{result}', \
             assigned_to = 'stf_a', proposed_by = 'stf_a', decided_by = 'stf_b' \
             WHERE subject = '{subject}'"
        ));
    };
    close(1, "confirmed");
    close(2, "false_alarm");
    let call =
        admitted::<op::GetRuleQuality>(Caller::Staff, 1, &[kit_contract::Approval::Permission]);
    let request = GetRuleQualityRequest::accept(serde_json::json!({})).unwrap();
    let mut ctx = world.context();
    let report = world
        .module
        .get_rule_quality(&mut ctx, &call, request)
        .await
        .unwrap();
    let big = report
        .rules
        .iter()
        .find(|r| r.rule_id.as_str() == "big")
        .unwrap();
    assert_eq!(
        (
            big.hits,
            big.confirmed,
            big.false_hits,
            big.open,
            big.missed
        ),
        (3, 1, 1, 0, 0)
    );
    assert_eq!(big.value_saved.minor_units(), 5_000);
    assert!(!big.review_due);
    assert!(
        report.rules.iter().any(|r| r.hits == 0 && r.review_due),
        "{:?}",
        report.rules
    );
}
