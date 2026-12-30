// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lateness, events of other modules, the background work, and what a decision takes in.

use kit_contract::{Caller, Declared, Value, Wire};
use kit_ids::{Instant, SystemClock};
use risk::{Incoming, RiskApi, RiskError, RiskOutcome, op};

use crate::world::{PARTY, World, admitted, payment, rule};

const PAYEE: &str = "pty_01m8qedc00e008000000000009";

fn now() -> Instant {
    kit_ids::Clock::now(&SystemClock)
}

pub(crate) async fn event(world: &World, kind: &str, id: &str, data: serde_json::Value) {
    let mut ctx = world.context();
    let (data, module) = (&data, &world.module);
    ctx.transaction_boxed(kit_db::Cause::operation("risk.Observe"), |tx| {
        Box::pin(async move {
            let at = now();
            let event = Incoming { kind, id, at, data };
            module.take_event(tx, event).await.unwrap();
            Ok::<_, kit_db::DbError>(())
        })
    })
    .await
    .unwrap();
}

// Verifies: RSK-002, RSK-005.
#[tokio::test]
async fn a_key_answered_with_no_decision_may_be_asked_again() {
    let world = World::new(&[]).await;
    world.tamper(
        "CREATE FUNCTION risk.slow() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
         $$ BEGIN PERFORM pg_sleep(0.6); RETURN NEW; END $$;
         CREATE TRIGGER slow BEFORE INSERT ON risk.decision FOR EACH ROW EXECUTE FUNCTION risk.slow()",
    );
    let request = <op::Decide as Declared>::Request::accept(payment(1, 100, PAYEE)).unwrap();
    let call = admitted::<op::Decide>(Caller::System, 1, &[]);
    world.around.settings.lock().unwrap().decision_deadline_ms = 150;
    let mut ctx = world.context();
    let halted = world.module.decide(&mut ctx, &call, request.clone()).await;
    let found = format!("{:?}", halted.unwrap_err());
    let late = format!(
        "{:?}",
        kit_contract::Halt::<RiskError>::from(RiskError::DecisionNotAvailable)
    );
    assert_eq!(found, late);
    // Nothing of "no decision" is kept, and nothing is allowed by it.
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.decision"), "0");
    world.around.settings.lock().unwrap().decision_deadline_ms = 20_000;
    let again = world.decide(1, &payment(1, 100, PAYEE)).await;
    let third = world.decide(1, &payment(1, 100, PAYEE)).await;
    assert_eq!(again.decision_id, third.decision_id);
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.decision"), "1");
}

// Verifies: RSK-012, RSK-015.
#[tokio::test]
async fn events_of_other_modules_become_signals_once() {
    let world = World::new(&[rule(
        "after_pin",
        r#"{"field":"security_event","operator":"is","value":"pin_changed"}"#,
        r#""decision":"hold""#,
        10,
    )])
    .await;
    let data = serde_json::json!({"partyId": PARTY});
    for _ in 0..2 {
        event(&world, "identity.pinChanged", "evt-1", data.clone()).await;
    }
    let moved = serde_json::json!({"movementId":"mov_1","movementType":"cash_in",
        "amount":{"currencyCode":"XAF","minorUnits":"700"},"destinationPartyId":PARTY});
    for _ in 0..2 {
        event(&world, "movement.completed", "evt-2", moved.clone()).await;
    }
    let sums = "SELECT string_agg(code || ':' || amount, ',' ORDER BY code) FROM risk.signal_entry";
    assert_eq!(world.db.ask(sums), "cash:700,in:700");
    assert_eq!(
        world.outcome(1, &payment(1, 100, PAYEE)).await,
        RiskOutcome::Hold
    );
}

// Verifies: RSK-012.
#[tokio::test]
async fn a_payment_to_a_payee_of_this_minute_meets_its_rule() {
    let world = World::new(&[rule(
        "young_payee",
        r#"{"field":"payee_added_age","operator":"below","value":1800}"#,
        r#""decision":"hold""#,
        10,
    )])
    .await;
    // A payee that was saved, but not the one that is paid.
    let mut added = serde_json::json!({"partyId": PARTY, "kind": "TRANSFER_PAYEE_KIND_WALLET",
        "payeeId": "pye_01m8qedc00e008000000000001",
        "receiverRef": "pty_01m8qedc00e008000000000008"});
    event(&world, "transfer.payeeAdded", "evt-1", added.clone()).await;
    let paid = world.outcome(1, &payment(1, 100, PAYEE)).await;
    assert_eq!(paid, RiskOutcome::Allow);
    added["receiverRef"] = PAYEE.into();
    event(&world, "transfer.payeeAdded", "evt-2", added).await;
    let paid = world.outcome(2, &payment(2, 100, PAYEE)).await;
    assert_eq!(paid, RiskOutcome::Hold);
}

// Verifies: RSK-014, RSK-051.
#[tokio::test]
async fn background_work_folds_reports_and_recalculates() {
    let world = World::new(&[]).await;
    *world.around.reports.lock().unwrap() = Some(Vec::new());
    world.outcome(1, &payment(1, 250, PAYEE)).await;
    let mut ctx = world.context();
    let later = Instant::from_unix_millis(now().unix_millis() + 1_000).unwrap();
    world.module.fold(&mut ctx, later, 100).await.unwrap();
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM risk.pending"), "0");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM risk.report WHERE NOT accepted"),
        "1"
    );
    assert_eq!(*world.around.differ.lock().unwrap(), 0);
    let sent = world.around.reports.lock().unwrap().clone().unwrap();
    assert!(sent.len() == 1 && !sent[0].contains(PARTY), "{sent:?}");
    *world.around.accept.lock().unwrap() = true;
    world.tamper("UPDATE risk.bucket SET amount = amount + 1");
    world.around.settings.lock().unwrap().zone_offset_seconds = 86_400;
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM risk.report WHERE NOT accepted"),
        "0"
    );
    assert!(*world.around.differ.lock().unwrap() > 0);
}

// Verifies: RSK-010.
#[tokio::test]
async fn a_decision_takes_no_other_field_and_keeps_no_account_number() {
    let world = World::new(&[]).await;
    let mut other: Value = payment(1, 100, PAYEE);
    other["payeeName"] = "Jane".into();
    let read = <op::Decide as Declared>::Request::accept(other);
    assert!(read.is_ok_and(|r| !r.write().to_string().contains("Jane")));
    *world.around.account.lock().unwrap() = Some("CM2100020000111".to_owned());
    world.outcome(1, &payment(2, 100, PAYEE)).await;
    let kept = world
        .db
        .ask("SELECT string_agg(record, '') FROM risk.decision");
    assert!(!kept.contains("CM2100020000111"));
}

// Verifies: RSK-023.
#[tokio::test]
async fn preview_and_decision_answer_the_same_on_the_same_facts() {
    let world = World::new(&[rule(
        "large",
        r#"{"field":"amount","operator":"at_least","value":1000}"#,
        r#""decision":"hold""#,
        10,
    )])
    .await;
    for (key, amount) in [(1, 999), (2, 1_000), (3, 5_000)] {
        let mut preview = payment(key, amount, PAYEE);
        preview["preview"] = true.into();
        let seen = world.outcome(key + 100, &preview).await;
        assert_eq!(world.outcome(key, &payment(key, amount, PAYEE)).await, seen);
    }
}

// Verifies: RSK-020.
#[test]
fn a_rule_that_matches_every_act_is_refused_and_a_narrow_one_is_not() {
    let read =
        |text: String| risk::RuleSet::read(1, &format!("[{text}]"), "[]", &crate::world::catalog());
    let refuse = r#""decision":"refuse""#;
    for when in [
        r#"{"field":"amount","operator":"at_least","value":0}"#,
        r#"{"any":[{"field":"amount","operator":"below","value":5},{"field":"amount","operator":"at_least","value":5}]}"#,
        r#"{"field":"device_age","operator":"known"}"#,
    ] {
        assert!(read(rule("all", when, refuse, 1)).is_err(), "{when}");
    }
    let narrow = rule(
        "some",
        r#"{"field":"amount","operator":"at_least","value":1}"#,
        refuse,
        1,
    );
    assert!(read(narrow).is_ok());
}
