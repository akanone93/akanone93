// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Goals: refusals, limits, repeats, races and stops.

use core::sync::atomic::Ordering;

use kit_ids::{MovementId, SavingsId};
use savings::GoalMovement;
use serde_json::json;

use crate::world::{World, goal_request, money};

fn error(code: &str) -> Result<serde_json::Value, String> {
    Err(code.to_owned())
}

// Verifies: SAV-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_has_one_pot_and_the_number_of_goals_is_bounded() {
    let world = World::new().await;
    world.module.outside().state().settings.max_goals = 1;
    let (a, b) = tokio::join!(
        world.me("CreateGoal", 1, goal_request()),
        world.me("CreateGoal", 2, goal_request())
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let (key, first) = if a.is_ok() { (1, a) } else { (2, b) };
    assert_eq!(world.me("CreateGoal", key, goal_request()).await, first);
    let mut other = goal_request();
    other["target"] = money(6000);
    assert_eq!(world.me("CreateGoal", key, other).await, error("WLT-0007"));
    let full = world.me("CreateGoal", 3, goal_request()).await;
    assert_eq!(full, error("WLT-2000"));
    assert_eq!(world.module.outside().state().pots.len(), 1);
}

// Verifies: SAV-001.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_reaches_the_goal_of_somebody_else() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({"lockUntil": "2027-07-01"})).await;
    let by_id = json!({"goalId": goal});
    for name in ["GetGoal", "CloseGoal", "CancelEmergencyExit"] {
        let refused = world.stranger(name, 2, by_id.clone()).await;
        assert_eq!(refused, error("WLT-0004"), "{name}");
    }
    let change = json!({"goalId": goal, "target": money(9)});
    assert_eq!(
        world.stranger("UpdateGoal", 3, change).await,
        error("WLT-0004")
    );
    for (name, wallet) in [
        ("PrepareWithdrawal", "destinationWalletId"),
        ("PrepareContribution", "sourceWalletId"),
    ] {
        let mut request = json!({"goalId": goal, "amount": money(1)});
        request[wallet] = json!("wal_01m8qedc00e008000000000099");
        let refused = world.stranger(name, 4, request.clone()).await;
        assert_eq!(refused, error("WLT-0004"), "{name}");
        // Not even the owner names the wallet of somebody else.
        assert_eq!(world.me(name, 5, request).await.unwrap_err().len(), 8);
    }
    let listed = world.stranger("ListGoals", 6, json!({})).await.unwrap();
    assert_eq!(listed.get("goals"), None);
}

// Verifies: SAV-010, SAV-011. Example: SAV-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_locked_goal_opens_only_after_the_emergency_time() {
    let world = World::new().await;
    let (goal, pot) = world.goal(1, json!({"lockUntil": "2027-07-01"})).await;
    world.fill(&pot, 500);
    let out = json!({"goalId": goal, "amount": money(500),
        "destinationWalletId": "wal_01m8qedc00e008000000000001"});
    let locked = world.me("PrepareWithdrawal", 2, out.clone()).await;
    assert_eq!(locked, error("WLT-2001"));
    let shorter = json!({"goalId": goal, "lockUntil": "2027-06-01"});
    assert_eq!(world.me("UpdateGoal", 3, shorter).await, error("WLT-2001"));
    let by_id = json!({"goalId": goal});
    let asked = world.approved("RequestEmergencyExit", 4, by_id.clone());
    let at = asked.await.unwrap()["goal"]["exitAvailableAt"].clone();
    let again = world.approved("RequestEmergencyExit", 5, by_id.clone());
    assert_eq!(again.await.unwrap()["goal"]["exitAvailableAt"], at);
    let early = world.me("PrepareWithdrawal", 6, out.clone()).await;
    assert_eq!(early, error("WLT-2001"));
    later(&world, "25 hours");
    assert!(world.me("PrepareWithdrawal", 7, out.clone()).await.is_ok());
    world
        .me("CancelEmergencyExit", 8, by_id.clone())
        .await
        .unwrap();
    world
        .approved("RequestEmergencyExit", 9, by_id)
        .await
        .unwrap();
    let restarted = world.me("PrepareWithdrawal", 10, out).await;
    assert_eq!(restarted, error("WLT-2001"));
}

/// Lets the time of the requests pass, as only the owner of the database can.
fn later(world: &World, time: &str) {
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         ALTER TABLE savings.goal DISABLE TRIGGER goal_guard;
         UPDATE savings.goal SET exit_requested_at = exit_requested_at - interval '{time}',
             exit_allowed_at = exit_allowed_at - interval '{time}';
         ALTER TABLE savings.goal ENABLE TRIGGER goal_guard"
    ));
}

// Verifies: SAV-010, SAV-011, SAV-012.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_itself_keeps_the_lock() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({"lockUntil": "2027-07-01"})).await;
    let by_id = json!({"goalId": goal});
    world
        .approved("RequestEmergencyExit", 2, by_id)
        .await
        .unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.UpdateGoal', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE savings.goal SET lock_until = '2026-12-02'",
        "UPDATE savings.goal SET lock_until = NULL",
        "UPDATE savings.goal SET exit_allowed_at = exit_allowed_at - interval '1 day'",
        "UPDATE savings.goal SET exit_requested_at = now() - interval '2 days', \
         exit_allowed_at = now() - interval '1 day'",
        "UPDATE savings.goal SET owner_party = gen_random_uuid()",
        "INSERT INTO savings.goal SELECT * FROM savings.goal",
        "DELETE FROM savings.goal",
    ] {
        let role = "SET LOCAL ROLE savings_write";
        let done = world
            .db
            .psql("savings", &["BEGIN", cause, role, statement, "COMMIT"]);
        assert!(done.is_err(), "{statement}");
    }
}

// Verifies: SAV-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_completed_movement_counts_once_and_a_target_is_told_once() {
    let world = World::new().await;
    let (goal, pot) = world.goal(1, json!({})).await;
    let by_id = json!({"goalId": goal});
    let empty = world.me("GetGoal", 2, by_id.clone()).await.unwrap();
    assert_eq!(empty["goal"].get("forecastMonth"), None);
    let take = async |number: u32, units: i64| {
        let movement = format!("mov_01m8qedc00e0080000000000{number:02}");
        let done = GoalMovement {
            movement: MovementId::parse(&movement).unwrap(),
            goal: SavingsId::parse(&goal).unwrap(),
            amount: crate::outside::xaf(units),
        };
        let mut context = world.context();
        world
            .module
            .goal_movement_completed(&mut context, done)
            .await
    };
    world.fill(&pot, 900);
    take(1, 900).await.unwrap();
    take(1, 900).await.unwrap();
    let saving = world.me("GetGoal", 3, by_id.clone()).await.unwrap();
    // 4100 missing at 900 in 90 days: 410 days after 1 December 2026.
    assert_eq!(saving["goal"]["forecastMonth"], "2028-01-01");
    world.fill(&pot, 4100);
    take(2, 4100).await.unwrap();
    take(3, 1).await.unwrap();
    let told = "SELECT count(*) FROM savings.kit_outbox WHERE kind LIKE 'savings.goalReached%'";
    assert_eq!(world.db.ask(told), "1");
    assert_eq!(world.db.ask("SELECT count(*) FROM savings.goal_entry"), "3");
    let done = world.me("GetGoal", 4, by_id).await.unwrap();
    assert_eq!(done["goal"]["state"], "SAVINGS_GOAL_STATE_REACHED");
}

// Verifies: SAV-012.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_empty_goal_closes_and_closing_is_final() {
    let world = World::new().await;
    let (goal, pot) = world.goal(1, json!({})).await;
    let by_id = json!({"goalId": goal});
    world.fill(&pot, 1);
    let full = world.me("CloseGoal", 2, by_id.clone()).await;
    assert_eq!(full, error("WLT-2002"));
    world.fill(&pot, -1);
    let closed = world.me("CloseGoal", 3, by_id.clone()).await;
    assert_eq!(world.me("CloseGoal", 3, by_id.clone()).await, closed);
    let change = json!({"goalId": goal, "target": money(9)});
    assert_eq!(world.me("UpdateGoal", 4, change).await, error("WLT-0004"));
}

// Verifies: SAV-001.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_stop_at_any_step_and_a_repeat_make_one_goal_and_close_it_once() {
    for step in 1.. {
        let world = std::sync::Arc::new(World::new().await);
        world.stop.0.store(step, Ordering::SeqCst);
        let running = world.clone();
        let call = async move { running.me("CreateGoal", 1, goal_request()).await };
        let stopped = tokio::spawn(call).await.is_err();
        world.stop.0.store(0, Ordering::SeqCst);
        let answer = world.me("CreateGoal", 1, goal_request()).await.unwrap();
        assert_eq!(world.db.ask("SELECT count(*) FROM savings.goal"), "1");
        assert_eq!(world.module.outside().state().pots.len(), 1);
        let by_id = json!({"goalId": answer["goal"]["id"]});
        world.stop.0.store(step, Ordering::SeqCst);
        let running = world.clone();
        let request = by_id.clone();
        let close = async move { running.me("CloseGoal", 2, request).await };
        let halted = tokio::spawn(close).await.is_err();
        world.stop.0.store(0, Ordering::SeqCst);
        let closed = world.me("CloseGoal", 2, by_id).await.unwrap();
        assert_eq!(closed["goal"]["state"], "SAVINGS_GOAL_STATE_CLOSED");
        if !stopped && !halted {
            assert!(step > 3, "the flow has boundaries");
            break;
        }
    }
}

// Verifies: SAV-067.
// Example: SAV-067/a.
#[tokio::test(flavor = "multi_thread")]
async fn at_full_age_the_rules_of_the_guardian_end() {
    let world = World::new().await;
    let child = "pty_01jv000000e00800000000000c";
    let wards = (crate::outside::ME.to_owned(), child.to_owned());
    world.module.outside().state().wards.insert(wards);
    let (goal, _) = world.goal(1, json!({"holderPartyId": child})).await;
    let rule = "00000000-0000-4000-8000-000000000007";
    let goal_id = kit_ids::SavingsId::parse(&goal).unwrap().to_bytes();
    let goal_id = uuid::text(goal_id);
    crate::stage_groups::by_hand(
        &world,
        &format!(
            "INSERT INTO savings.mandate (id, rule_id, request_key, request_content, state)
             VALUES ('{rule}', '{rule}', 'ward', '', 'live');
             INSERT INTO savings.rule (id, goal_id, actor, source_wallet, kind, period, day,
                 amount, max_per_run, max_per_month, approval_id, mandate_id, state,
                 start_date)
             VALUES ('{rule}', '{goal_id}', '{}', '{rule}', 'fixed_plan', 'monthly', 1, 5000,
                 5000, 9000, '{rule}', '{rule}', 'active', '2026-12-01')",
            crate::stage_groups::party_hex(crate::outside::ME)
        ),
    );
    let mut context = world.context();
    let holder = crate::outside::party(child);
    world
        .module
        .holder_of_age(&mut context, holder)
        .await
        .unwrap();
    let after = world.db.ask(&format!(
        "SELECT r.state || ' ' || (g.controller_party IS NULL)
         FROM savings.rule AS r JOIN savings.goal AS g ON g.id = r.goal_id
         WHERE r.id = '{rule}'"
    ));
    assert_eq!(after, "ended true");
}

/// The text form of the bytes of a UUID.
mod uuid {
    pub(super) fn text(bytes: [u8; 16]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}
