// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Saving rules: approval, bounds, floor, one movement for each period, lost answers, stops.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use jiff::civil::date;
use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_ids::MovementId;
use savings::{IncomeOrigin, Seen};
use serde_json::{Value, json};

use crate::outside::{wallet, xaf};
use crate::world::{World, money};

const SOURCE: &str = "wal_01m8qedc00e008000000000001";

fn plan(goal: &str, amount: i64, month: i64) -> Value {
    json!({"goalId": goal, "sourceWalletId": SOURCE, "kind": "SAVINGS_RULE_KIND_FIXED_PLAN",
        "amount": money(amount), "period": "SAVINGS_RULE_PERIOD_DAILY",
        "maxPerRun": money(amount), "maxPerMonth": money(month), "paused": false})
}

fn of_kind(goal: &str, kind: &str, field: &str, value: Value) -> Value {
    let mut request = json!({"goalId": goal, "sourceWalletId": SOURCE, "kind": kind,
        "maxPerRun": money(100_000), "maxPerMonth": money(100_000), "paused": false});
    request[field] = value;
    request
}

async fn run(world: &World) {
    let mut context = world.context();
    world.module.run_rules(&mut context).await.unwrap();
}

fn moved(world: &World) -> usize {
    world.module.outside().state().moved.len()
}

fn balance(world: &World) -> i64 {
    world.module.outside().state().balance(wallet("01"))
}

fn count(world: &World, sql: &str) -> String {
    world.db.ask(&format!("SELECT count(*) FROM savings.{sql}"))
}

fn today(world: &World, day: i8) {
    world.module.outside().state().today = date(2026, 12, day);
}

fn seen(number: u32, units: i64) -> Seen {
    let movement = format!("mov_01m8qedc00e0080000000000{number:02}");
    Seen {
        movement: MovementId::parse(&movement).unwrap(),
        wallet: wallet("01"),
        amount: xaf(units),
    }
}

// Verifies: SAV-003, SAV-007. Example: SAV-007/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_programs_at_once_move_a_plan_once_for_its_period() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let rule = world.approved("PutRule", 2, plan(&goal, 50, 500)).await;
    assert_eq!(rule.unwrap()["rule"]["state"], "SAVINGS_RULE_STATE_ACTIVE");
    assert_eq!(world.module.outside().state().mandates.len(), 1);
    let mut one = world.context();
    let mut two = world.context();
    let (a, b) = tokio::join!(
        world.module.run_rules(&mut one),
        world.module.run_rules(&mut two)
    );
    assert!(a.is_ok() && b.is_ok());
    run(&world).await;
    assert_eq!((moved(&world), balance(&world)), (1, 99_950));
    today(&world, 2);
    run(&world).await;
    assert_eq!(moved(&world), 2);
}

// Verifies: SAV-008, SAV-009. Example: SAV-008/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_below_the_floor_is_skipped_wholly_and_the_third_pauses_the_rule() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({"floor": money(100)})).await;
    world
        .module
        .outside()
        .state()
        .add_money(wallet("01"), -99_880);
    world
        .approved("PutRule", 2, plan(&goal, 50, 500))
        .await
        .unwrap();
    for day in 1..=4 {
        today(&world, day);
        run(&world).await;
    }
    assert_eq!((moved(&world), balance(&world)), (0, 120));
    assert_eq!(
        count(
            &world,
            "rule_run WHERE state = 'skipped' AND reason = 'floor'"
        ),
        "3"
    );
    assert_eq!(count(&world, "rule WHERE state = 'paused'"), "1");
    assert_eq!(
        count(&world, "kit_outbox WHERE kind LIKE 'savings.ruleSkipped%'"),
        "3"
    );
    assert_eq!(
        count(&world, "kit_outbox WHERE kind LIKE 'savings.rulePaused%'"),
        "1"
    );
}

// Verifies: SAV-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_needs_an_approval_to_start_or_raise_and_never_another_wallet() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let new = plan(&goal, 50, 500);
    assert_eq!(
        world.me("PutRule", 2, new.clone()).await,
        Err("WLT-0012".into())
    );
    let mut theirs = new.clone();
    theirs["sourceWalletId"] = json!("wal_01m8qedc00e008000000000099");
    assert_eq!(
        world.approved("PutRule", 3, theirs).await,
        Err("WLT-0004".into())
    );
    let foreign = world.stranger("PutRule", 4, new.clone()).await;
    assert_eq!(foreign, Err("WLT-0004".into()));
    let made = world.approved("PutRule", 5, new.clone()).await.unwrap();
    let mut change = new.clone();
    change["ruleId"] = made["rule"]["id"].clone();
    change["maxPerMonth"] = money(501);
    assert_eq!(
        world.me("PutRule", 6, change.clone()).await,
        Err("WLT-0012".into())
    );
    change["maxPerMonth"] = money(400);
    change["paused"] = json!(true);
    world.me("PutRule", 7, change.clone()).await.unwrap();
    run(&world).await;
    assert_eq!(moved(&world), 0);
    change["paused"] = json!(false);
    assert_eq!(
        world.me("PutRule", 8, change.clone()).await,
        Err("WLT-0012".into())
    );
    world.approved("PutRule", 9, change).await.unwrap();
    assert_eq!(
        world.module.outside().state().mandates.len(),
        1,
        "the former one ended"
    );
}

// Verifies: SAV-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_ends_for_good_with_the_approval_of_its_owner_only() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let new = plan(&goal, 50, 500);
    let made = world.approved("PutRule", 2, new.clone()).await.unwrap();
    let end = json!({"ruleId": made["rule"]["id"]});
    let signed_in = Ask::new(crate::world::operation("EndRule"), Caller::Customer).unwrap();
    let signed_in = signed_in.showing(&[Approval::Session]);
    let without = world.send(signed_in, "EndRule", 3, end.clone()).await;
    assert_eq!(without, Err("WLT-0012".into()));
    let foreign = world.stranger("EndRule", 4, end.clone()).await;
    assert_eq!(foreign, Err("WLT-0004".into()));
    assert_eq!(world.module.outside().state().mandates.len(), 1);
    let ended = world.approved("EndRule", 5, end.clone()).await.unwrap();
    assert_eq!(ended["rule"]["state"], "SAVINGS_RULE_STATE_ENDED");
    assert_eq!(world.module.outside().state().mandates.len(), 0);
    let again = world.approved("EndRule", 5, end.clone()).await.unwrap();
    assert_eq!(again, ended, "the same request has the same answer");
    let twice = world.approved("EndRule", 6, end).await;
    assert_eq!(twice, Err("WLT-0004".into()));
    let mut revived = new;
    revived["ruleId"] = made["rule"]["id"].clone();
    let revived = world.approved("PutRule", 7, revived).await;
    assert_eq!(revived, Err("WLT-0004".into()));
    run(&world).await;
    assert_eq!(moved(&world), 0);
}

// Verifies: SAV-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_month_never_takes_more_than_was_approved() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    world
        .approved("PutRule", 2, plan(&goal, 50, 120))
        .await
        .unwrap();
    for day in 1..=4 {
        today(&world, day);
        run(&world).await;
    }
    assert_eq!(balance(&world), 99_900);
    assert_eq!(count(&world, "rule_run WHERE reason = 'limit'"), "2");
}

// Verifies: SAV-004. Example: SAV-004/a.
#[tokio::test(flavor = "multi_thread")]
async fn round_ups_are_collected_once_a_day_without_returned_payments() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let rule = of_kind(
        &goal,
        "SAVINGS_RULE_KIND_ROUND_UP",
        "roundingUnit",
        money(1000),
    );
    world.approved("PutRule", 2, rule).await.unwrap();
    let mut context = world.context();
    let module = &world.module;
    for paid in [seen(1, 4320), seen(1, 4320), seen(2, 5800), seen(3, 100)] {
        module.payment_completed(&mut context, paid).await.unwrap();
    }
    module
        .payment_returned(&mut context, seen(3, 100).movement)
        .await
        .unwrap();
    // A return that arrives before its payment leaves it out too.
    module
        .payment_returned(&mut context, seen(4, 1).movement)
        .await
        .unwrap();
    module
        .payment_completed(&mut context, seen(4, 1))
        .await
        .unwrap();
    run(&world).await;
    assert_eq!(moved(&world), 0, "the day has not ended");
    today(&world, 2);
    run(&world).await;
    run(&world).await;
    assert_eq!((moved(&world), balance(&world)), (1, 99_120));
}

// Verifies: SAV-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_is_taken_once_and_only_of_money_from_outside() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let rule = of_kind(
        &goal,
        "SAVINGS_RULE_KIND_INCOME_SHARE",
        "share",
        json!({"value": 100_000}),
    );
    world.approved("PutRule", 2, rule).await.unwrap();
    let mut context = world.context();
    let module = &world.module;
    for (number, origin) in [
        (1, IncomeOrigin::Own),
        (2, IncomeOrigin::Return),
        (3, IncomeOrigin::Reversal),
        (4, IncomeOrigin::Outside),
        (4, IncomeOrigin::Outside),
    ] {
        module
            .money_received(&mut context, seen(number, 1009), origin)
            .await
            .unwrap();
    }
    run(&world).await;
    assert_eq!((moved(&world), balance(&world)), (1, 99_900));
}

// Verifies: SAV-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_surplus_of_a_month_moves_after_its_last_business_date() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let kind = "SAVINGS_RULE_KIND_MONTH_END_SURPLUS";
    let mut rule = of_kind(&goal, kind, "threshold", money(99_000));
    rule["maxPerRun"] = money(700);
    world.approved("PutRule", 2, rule).await.unwrap();
    today(&world, 31);
    run(&world).await;
    assert_eq!(moved(&world), 0);
    world.module.outside().state().today = date(2027, 1, 4);
    run(&world).await;
    run(&world).await;
    assert_eq!((moved(&world), balance(&world)), (1, 99_300));
}

// Verifies: SAV-007.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_lost_answer_the_outcome_is_asked_and_the_wallet_waits() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    world
        .approved("PutRule", 2, plan(&goal, 50, 500))
        .await
        .unwrap();
    world
        .approved("PutRule", 3, plan(&goal, 70, 500))
        .await
        .unwrap();
    world.module.outside().deaf.store(true, Ordering::SeqCst);
    run(&world).await;
    assert_eq!(
        moved(&world),
        1,
        "one unfinished run for each source wallet"
    );
    assert_eq!(count(&world, "rule_run WHERE state = 'claimed'"), "1");
    world.module.outside().deaf.store(false, Ordering::SeqCst);
    run(&world).await;
    run(&world).await;
    assert_eq!((moved(&world), balance(&world)), (2, 99_880));
    assert_eq!(count(&world, "rule_run WHERE state = 'done'"), "2");
}

// Verifies: SAV-002, SAV-007.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_stop_at_any_step_of_a_rule_and_its_run_leaves_one_movement() {
    for step in 1.. {
        let world = Arc::new(World::new().await);
        let (goal, _) = world.goal(1, json!({})).await;
        let request = plan(&goal, 50, 500);
        let go = |world: Arc<World>, request: Value| async move {
            let made = world.approved("PutRule", 2, request).await;
            run(&world).await;
            made
        };
        world.stop.0.store(step, Ordering::SeqCst);
        let stopped = tokio::spawn(go(world.clone(), request.clone()))
            .await
            .is_err();
        world.stop.0.store(0, Ordering::SeqCst);
        go(world.clone(), request).await.unwrap();
        assert_eq!((moved(&world), balance(&world)), (1, 99_950), "step {step}");
        assert_eq!(count(&world, "rule"), "1");
        assert_eq!(world.module.outside().state().mandates.len(), 1);
        if !stopped {
            assert!(step > 6, "the flow has boundaries");
            break;
        }
    }
}

// Verifies: SAV-002, SAV-067.
#[tokio::test(flavor = "multi_thread")]
async fn closing_a_goal_ends_its_rules_and_the_database_keeps_the_bounds() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    world
        .approved("PutRule", 2, plan(&goal, 50, 500))
        .await
        .unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.PutRule', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE savings.rule SET max_per_month = 9000",
        "INSERT INTO savings.rule_run SELECT * FROM savings.rule_run",
        "SELECT savings.apply_rule(to_jsonb(r) || '{\"max_per_month\": 9000, \
         \"mandate_id\": null}') FROM savings.rule AS r",
    ] {
        let role = "SET LOCAL ROLE savings_write";
        let steps = ["BEGIN", cause, role, statement, "COMMIT"];
        assert!(world.db.psql("savings", &steps).is_err(), "{statement}");
    }
    let by_id = json!({"goalId": goal});
    world.me("CloseGoal", 3, by_id.clone()).await.unwrap();
    assert_eq!(world.module.outside().state().mandates.len(), 0);
    run(&world).await;
    assert_eq!(moved(&world), 0);
    let shown = world.me("GetGoal", 4, by_id).await.unwrap();
    assert_eq!(shown.get("rules"), None);
}

// Verifies: TRS-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_five_days_counts_no_failure_and_makes_no_day_up() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    world
        .approved("PutRule", 2, plan(&goal, 50, 500))
        .await
        .unwrap();
    let before = balance(&world);
    world.module.outside().state().stopped = true;
    for day in 1..=5 {
        today(&world, day);
        run(&world).await;
    }
    assert_eq!(balance(&world), before);
    let stopped = "rule_run WHERE state = 'failed' AND reason = 'stopped'";
    assert_eq!(count(&world, stopped), "5");
    assert_eq!(
        count(&world, "rule WHERE state = 'active' AND failures = 0"),
        "1"
    );
    let told = "kit_outbox WHERE kind LIKE 'savings.ruleSkipped%'";
    assert_eq!(count(&world, told), "5");

    world.module.outside().state().stopped = false;
    today(&world, 6);
    run(&world).await;
    run(&world).await;
    assert_eq!(balance(&world), before - 50);
}
