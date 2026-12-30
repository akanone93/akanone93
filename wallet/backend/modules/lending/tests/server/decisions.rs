// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision: the rules, what the system and staff may decide, and the review of a refusal.

use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use lending::decision::{Inputs, Score, Verdict, check_policy, decide, room};
use serde_json::{Value, json};

use crate::applications::submit;
use crate::fakes::{assessment, policy, product, xaf};
use crate::world::{World, app, customer, operation};

/// A submitted application of the person, decided by the system.
pub(crate) async fn decided(change: impl FnOnce(&World)) -> World {
    let world = World::staged("").await;
    change(&world);
    world
        .call("SubmitApplication", submit(&app(1)))
        .await
        .unwrap();
    world.module.tidy(&mut world.context()).await.unwrap();
    world
}

fn inputs() -> Inputs {
    Inputs {
        policy: policy(),
        assessment: Some(assessment()),
        age: Some(30),
        level: 2,
        own_instalments: 0,
        free: 5_000_000,
        asked: 1_200_000,
        term: 6,
        payout: "2027-01-15".to_owned(),
        first_due_days: 31,
    }
}

fn large() -> lending::product::Product {
    let mut large = product("classic");
    large.amount_max = 2_000_000;
    large
}

// Verifies: LND-022.
// Example: LND-022/a.
#[test]
fn an_instalment_fits_the_room_or_the_amount_is_smaller() {
    let mut asked = inputs();
    let found = asked.assessment.as_mut().unwrap();
    (found.income, found.elsewhere) = (800_000, 100_000);
    assert_eq!(room(&asked), Some(220_000));
    let outcome = decide(&asked, &large());
    assert_eq!(
        (outcome.verdict, outcome.amount),
        (Verdict::Approve, Some(1_200_000))
    );
    asked.own_instalments = 120_000;
    let smaller = decide(&asked, &large()).amount.unwrap();
    assert!(smaller < 1_200_000, "{smaller}");
    asked.own_instalments = 220_000;
    let none = decide(&asked, &large());
    assert_eq!(none.verdict, Verdict::Refuse);
    assert_eq!(none.reasons, ["affordability"]);
}

// Verifies: LND-020, LND-025.
#[test]
fn a_part_that_does_not_answer_leads_to_a_person() {
    let large = large();
    for (change, reason) in [
        (0, "bureau_unanswered"),
        (1, "scoring_unanswered"),
        (2, "assessment_unanswered"),
    ] {
        let mut asked = inputs();
        let found = asked.assessment.as_mut().unwrap();
        // Also where the rules would refuse.
        found.income = 0;
        match change {
            0 => found.bureau_defaults = None,
            1 => found.score = Score::Unanswered,
            _ => asked.assessment = None,
        }
        let outcome = decide(&asked, &large);
        assert_eq!(outcome.verdict, Verdict::Refer);
        assert_eq!(outcome.reasons, [reason]);
    }
    let mut young = inputs();
    young.assessment.as_mut().unwrap().months_as_customer = 1;
    assert_eq!(decide(&young, &large).verdict, Verdict::Refer);
    young.age = None;
    assert_eq!(decide(&young, &large).verdict, Verdict::Refer);
}

// Verifies: LND-021.
#[test]
fn a_rule_of_a_protected_field_is_refused() {
    assert!(check_policy(&policy(), xaf()).is_ok());
    for field in [
        "religion",
        "sex",
        "health",
        "marital_status",
        "ethnic_group",
        "name",
    ] {
        let mut bad = policy();
        field.clone_into(&mut bad.rules[0].field);
        assert!(check_policy(&bad, xaf()).is_err(), "{field}");
    }
}

// Verifies: LND-020, LND-023, LND-024.
#[tokio::test]
async fn a_decision_is_stored_and_gives_the_same_result_again() {
    let world = decided(|_| {}).await;
    assert_eq!(world.column(1, "state"), "offered");
    assert_eq!(world.outside.get().assessed.len(), 1);
    world.module.tidy(&mut world.context()).await.unwrap();
    assert_eq!(world.outside.get().assessed.len(), 1);
    assert_eq!(world.count("lending.decision"), 1);
    let stored = world.db.ask("SELECT inputs::text FROM lending.decision");
    let inputs: Inputs = serde_json::from_str(&stored).unwrap();
    let again = decide(&inputs, &product("classic"));
    assert_eq!(again.verdict, Verdict::Approve);
    assert_eq!(
        world
            .db
            .ask("SELECT approved_amount::text || rule_version::text FROM lending.decision"),
        format!("{}3", again.amount.unwrap())
    );
    for statement in [
        "UPDATE lending.decision SET approved_amount = 1",
        "DELETE FROM lending.decision",
        "UPDATE lending.offer SET amount_minor = 1",
    ] {
        assert!(!world.by_the_module(statement).is_empty(), "{statement}");
    }
    let offer = "INSERT INTO lending.offer SELECT application_id, 2, decision_number, currency, \
        amount_minor + 1, paid_out, term, total_cost, yearly_cost, cost_method, \
        penalty_text_code, cancellation_days, schedule, planned_payout, first_due_days, content, \
        '', 'a', 'b', 7, now(), NULL, NULL, false, cause_id FROM lending.offer";
    assert!(world.by_the_module(offer).contains("follows an approval"));
}

// Verifies: LND-026, LND-027.
#[tokio::test]
async fn a_refusal_has_its_main_reason_and_one_review() {
    let world = decided(|world| {
        let mut state = world.outside.get();
        let found = state.assessment.as_mut().unwrap();
        (found.bureau_defaults, found.spending) = (Some(2), 2_000_000);
    })
    .await;
    assert_eq!(world.column(1, "state"), "refused");
    assert_eq!(
        world.column(1, "reason_codes::text"),
        r#"["bureau_defaults"]"#
    );
    let asked = json!({"applicationId": app(1)});
    let answer = world
        .keyed(7, "RequestReview", asked.clone())
        .await
        .unwrap();
    assert_eq!(
        answer["application"]["state"],
        "LENDING_APPLICATION_STATE_REVIEW"
    );
    assert_eq!(
        world
            .keyed(7, "RequestReview", asked.clone())
            .await
            .unwrap(),
        answer
    );
    assert_eq!(
        world.call("RequestReview", asked).await.unwrap_err(),
        "WLT-0006"
    );
    assert_eq!(
        world.count("lending.application WHERE review_of IS NOT NULL"),
        1
    );
}

async fn by_staff(world: &World, approval: &[Approval], request: Value) -> Result<Value, String> {
    let ask = Ask::new(operation("DecideApplication"), Caller::Staff)
        .unwrap()
        .showing(approval);
    world.call_as(ask, "DecideApplication", request).await
}

const ONE: [Approval; 2] = [Approval::Permission, Approval::Reason];
const TWO: [Approval; 2] = [Approval::FourEyes, Approval::Reason];

fn approve(amount: i64) -> Value {
    json!({"applicationId": app(1), "choice": "LENDING_DECISION_CHOICE_APPROVE",
        "reasonCode": "checked", "term": 6,
        "amount": {"currencyCode": "XAF", "minorUnits": amount.to_string()}})
}

// Verifies: LND-022, LND-110.
#[tokio::test]
async fn staff_decide_only_what_they_may() {
    let world = World::staged("in review").await;
    let before = world.picture();
    let mut stale = approve(100_000);
    stale["etag"] = json!("99");
    for (request, code) in [
        (stale, "WLT-0006"),
        (approve(600_000), "WLT-0012"),
        (approve(2_000_000), "WLT-1952"),
    ] {
        assert_eq!(by_staff(&world, &ONE, request).await.unwrap_err(), code);
    }
    world.outside.get().related = Some(true);
    assert_eq!(
        by_staff(&world, &TWO, approve(100_000)).await.unwrap_err(),
        "WLT-1966"
    );
    world.outside.get().related = None;
    assert_eq!(
        by_staff(&world, &ONE, approve(100_000)).await.unwrap_err(),
        "WLT-0010"
    );
    world.outside.get().related = Some(false);
    world.outside.get().limit = Some(0);
    assert_eq!(
        by_staff(&world, &ONE, approve(100_000)).await.unwrap_err(),
        "WLT-1967"
    );
    world.outside.get().limit = Some(1_000_000);
    world.outside.get().assessment.as_mut().unwrap().income = 1_000;
    assert_eq!(
        by_staff(&world, &ONE, approve(100_000)).await.unwrap_err(),
        "WLT-1952"
    );
    world.outside.get().assessment = Some(assessment());
    assert_eq!(world.picture(), before);
    let answer = by_staff(&world, &TWO, approve(600_000)).await.unwrap();
    assert_eq!(
        answer["application"]["state"],
        "LENDING_APPLICATION_STATE_OFFERED"
    );
    assert_eq!(
        by_staff(&world, &TWO, approve(600_000)).await.unwrap_err(),
        "WLT-0006"
    );
    assert_eq!(
        world.count("lending.decision WHERE second_by IS NOT NULL"),
        1
    );
    let seen = world
        .call_as(
            customer("GetApplication"),
            "GetApplication",
            json!({"applicationId": app(1)}),
        )
        .await
        .unwrap();
    assert!(
        seen.get("inputs").is_none() && seen.get("offer").is_some(),
        "{seen}"
    );
}
