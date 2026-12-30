// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stored accrual and posting: once for each day and period, gaps, corrections, lost answers.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use jiff::civil::date;
use kit_ids::SavingsId;
use serde_json::json;

use crate::outside::wallet;
use crate::world::World;

/// A goal of 10,000 at 7.3% that was opened on 1 December.
async fn saving(world: &World) -> (String, String) {
    world.module.outside().state().settings.terms[0].tiers[0].rate_ppm = 73_000;
    let (goal, pot) = world.goal(1, json!({})).await;
    world.fill(&pot, 10_000);
    let _ = world.db.ask(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         UPDATE savings.goal SET created_at = '2026-12-01T10:00:00.000Z'",
    );
    (goal, pot)
}

async fn accrue(world: &World, day: i8) {
    let mut context = world.context();
    let closed = date(2026, 12, day);
    world
        .module
        .accrue_interest(&mut context, closed)
        .await
        .unwrap();
}

async fn post(world: &World, day: i8) {
    let mut context = world.context();
    let to = date(2026, 12, day);
    world.module.post_interest(&mut context, to).await.unwrap();
}

fn ask(world: &World, sql: &str) -> String {
    world.db.ask(&format!("SELECT {sql}"))
}

fn postings(world: &World) -> String {
    ask(
        world,
        "coalesce(string_agg(gross || '-' || tax || '=' || net || ' ' || state, ', '
         ORDER BY created_at), '') FROM savings.interest_posting",
    )
}

// Verifies: SAV-021, SAV-022. Example: SAV-021/a.
// Example: SAV-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn each_day_accrues_once_and_a_period_is_posted_once() {
    let world = World::new().await;
    saving(&world).await;
    accrue(&world, 30).await;
    accrue(&world, 30).await;
    let sum = "count(*) || ' ' || sum(accrued) FROM savings.interest_day";
    assert_eq!(ask(&world, sum), "30 60000000000000");
    let mut one = world.context();
    let mut two = world.context();
    let to = date(2026, 12, 30);
    let (a, b) = tokio::join!(
        world.module.post_interest(&mut one, to),
        world.module.post_interest(&mut two, to)
    );
    assert!(a.is_ok() && b.is_ok());
    post(&world, 30).await;
    assert_eq!(postings(&world), "60-3=57 done");
    assert_eq!(world.module.outside().state().moved.len(), 1);
}

// Verifies: SAV-022, SAV-023, SAV-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_gap_is_filled_and_a_corrected_day_is_posted_as_a_difference() {
    let world = World::new().await;
    let (goal, pot) = saving(&world).await;
    world.module.outside().deaf.store(true, Ordering::SeqCst);
    accrue(&world, 10).await;
    assert_eq!(ask(&world, "count(*) FROM savings.interest_day"), "0");
    world.module.outside().deaf.store(false, Ordering::SeqCst);
    accrue(&world, 10).await;
    post(&world, 10).await;
    let pot_key = (pot, "2026-12-05".to_owned());
    world
        .module
        .outside()
        .state()
        .closings
        .insert(pot_key, 15_000);
    let mut context = world.context();
    let id = SavingsId::parse(&goal).unwrap();
    let (from, closed) = (date(2026, 12, 5), date(2026, 12, 5));
    let module = &world.module;
    module
        .recalculate_interest(&mut context, id, from, closed)
        .await
        .unwrap();
    assert_eq!(ask(&world, "count(*) FROM savings.interest_day"), "11");
    world.module.outside().state().closings.clear();
    post(&world, 20).await;
    // 20 days at 2 and one more for the corrected day, less the 20 already posted.
    assert_eq!(postings(&world), "20-1=19 done");
    post(&world, 20).await;
    let by_id = json!({"subjectId": goal});
    let shown = world.me("GetInterestStatement", 9, by_id).await.unwrap();
    assert_eq!(shown["lines"].as_array().unwrap().len(), 20);
    assert_eq!(shown["lines"][4]["accrued"], "3.000000000000");
}

// Verifies: SAV-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_answer_is_asked_for_and_never_paid_twice_nor_more_than_accrued() {
    let world = World::new().await;
    saving(&world).await;
    accrue(&world, 10).await;
    world.module.outside().deaf.store(true, Ordering::SeqCst);
    post(&world, 10).await;
    assert_eq!(postings(&world), "20-1=19 claimed");
    world.module.outside().deaf.store(false, Ordering::SeqCst);
    post(&world, 10).await;
    assert_eq!(postings(&world), "20-1=19 done");
    assert_eq!(world.module.outside().state().moved.len(), 1);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Interest', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let over = "SELECT 1 / (savings.claim_posting(gen_random_uuid(), subject_id, 'x', \
         '2026-12-10', 1, 0) = 'OVER')::integer FROM savings.interest_posting";
    let role = "SET LOCAL ROLE savings_write";
    let steps = ["BEGIN", cause, role, over, "COMMIT"];
    assert!(
        world.db.psql("savings", &steps).is_ok(),
        "one unit too many"
    );
    let write = "UPDATE savings.interest_posting SET gross = 99";
    let steps = ["BEGIN", cause, role, write, "COMMIT"];
    assert!(world.db.psql("savings", &steps).is_err());
}

// Verifies: SAV-024.
#[tokio::test(flavor = "multi_thread")]
async fn a_lower_rate_waits_for_the_notice_and_a_higher_one_does_not() {
    for (ppm, expected) in [(36_500, "60000000000000"), (146_000, "100000000000000")] {
        let world = World::new().await;
        saving(&world).await;
        let mut new = world.module.outside().state().settings.terms[0].clone();
        new.version = 2;
        new.from = date(2026, 12, 11);
        new.tiers[0].rate_ppm = ppm;
        world.module.outside().state().settings.terms.push(new);
        accrue(&world, 30).await;
        let sum = "sum(accrued) FROM savings.interest_day";
        assert_eq!(ask(&world, sum), expected, "{ppm}");
        let told = "count(*) FROM savings.kit_outbox WHERE kind LIKE 'savings.rateChanged%'";
        assert_eq!(ask(&world, told), "1");
    }
}

// Verifies: SAV-026.
#[tokio::test(flavor = "multi_thread")]
async fn a_product_of_the_islamic_type_accrues_and_posts_nothing() {
    let world = World::new().await;
    saving(&world).await;
    world.module.outside().state().settings.terms[0].islamic = true;
    accrue(&world, 30).await;
    post(&world, 30).await;
    assert_eq!(ask(&world, "count(*) FROM savings.interest_day"), "0");
    assert_eq!(postings(&world), "");
}

// Verifies: SAV-022.
#[tokio::test(flavor = "multi_thread")]
async fn closing_posts_what_has_accrued_before_the_pot_may_close() {
    let world = World::new().await;
    let (goal, pot) = saving(&world).await;
    world.module.outside().state().today = date(2026, 12, 11);
    world.fill(&pot, -10_000);
    let kept = (pot.clone(), "2026-12-01".to_owned());
    world.module.outside().state().closings.insert(kept, 10_000);
    let by_id = json!({"goalId": goal});
    let full = world.me("CloseGoal", 2, by_id).await;
    assert_eq!(full, Err("WLT-2002".to_owned()));
    assert_eq!(postings(&world), "2-0=2 done");
    assert_eq!(
        world.module.outside().state().balance(wallet("01")),
        100_000
    );
}

// Verifies: SAV-022.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_stop_at_any_step_of_accrual_and_posting_pays_once() {
    for step in 1.. {
        let world = Arc::new(World::new().await);
        saving(&world).await;
        let go = |world: Arc<World>| async move {
            accrue(&world, 10).await;
            post(&world, 10).await;
        };
        world.stop.0.store(step, Ordering::SeqCst);
        let stopped = tokio::spawn(go(world.clone())).await.is_err();
        world.stop.0.store(0, Ordering::SeqCst);
        go(world.clone()).await;
        assert_eq!(postings(&world), "20-1=19 done", "step {step}");
        assert_eq!(world.module.outside().state().moved.len(), 1);
        if !stopped {
            assert!(step > 3, "the flow has boundaries");
            break;
        }
    }
}
