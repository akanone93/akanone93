// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work ends at each step boundary of cut-off, decision and payout in turn; afterwards
//! each batch is paid once.

use settlement::SettlementBatchDecision::Release;
use settlement::*;

use crate::faults::{events, resume};
use crate::world::{MERCHANT, World, line};
use crate::{approve, state};

/// Everything that the jobs and the two signers do once; a step that fails is left as it is.
async fn flow(world: &World, key: u32) {
    let mut context = world.context();
    let cut = world.module.cut_off(&mut context, MERCHANT, "ETB").await;
    drop(cut);
    let held = world.ask("SELECT id FROM settlement.batch WHERE state = 'held'");
    if !held.is_empty() {
        approve(world, &held, key, Release).await;
    }
    resume(world).await;
}

/// Ends the work at the boundary `nth`; says whether there was one.
async fn stopped_at(nth: u32) -> bool {
    let world = World::agreed(100, 100_000).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    assert_eq!(world.module.stop_at(nth), 0);
    flow(&world, 1).await;
    let stopped = world.module.stop_at(0) == 0;
    for key in 2..4 {
        flow(&world, key).await;
    }
    let id = world.ask("SELECT id FROM settlement.batch WHERE number = 1");
    assert_eq!(state(&world, &id), "paid", "stop {nth}");
    let paid = "SELECT count(*), sum(amount) FROM settlement.payout WHERE outcome = 'completed'";
    assert_eq!(world.ask(paid), "1|450000", "stop {nth}");
    let lines = "SELECT count(*) FROM settlement.batch_line";
    assert_eq!(world.ask(lines), "1", "stop {nth}");
    let reserve = "SELECT count(*), sum(amount) FROM settlement.reserve_item";
    assert_eq!(world.ask(reserve), "1|50000", "stop {nth}");
    assert_eq!(events(&world, "batchPaid"), "1", "stop {nth}");
    let parts = world.parts.state();
    let moved = parts.payments.values();
    let moved = moved.filter(|p| matches!(p, Payment::Completed { .. }));
    assert_eq!(moved.count(), 1, "stop {nth}");
    assert!(parts.submitted.iter().all(|s| s.0 == format!("{id}.1")));
    stopped
}

// Verifies: STL-010, STL-011, STL-022, STL-023.
#[tokio::test]
async fn a_stop_at_every_step_pays_each_batch_once() {
    let mut nth = 1;
    while stopped_at(nth).await {
        nth += 1;
        assert!(nth < 60, "the boundaries do not end");
    }
    // Cut-off, decision and payout have their boundaries.
    assert!(nth > 15, "only {nth}");
}

/// The same with a first payout that certainly fails: it is carried and paid once later.
async fn stopped_while_carried(nth: u32) -> bool {
    let world = World::agreed(100, 100_000).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    world.parts.state().fail_next = true;
    assert_eq!(world.module.stop_at(nth), 0);
    flow(&world, 1).await;
    let stopped = world.module.stop_at(0) == 0;
    for key in 2..7 {
        flow(&world, key).await;
    }
    let states = "SELECT state, payout, carried_in FROM settlement.batch \
                  WHERE payout > 0 ORDER BY number";
    let carried = "carried|450000|0\npaid|450000|450000";
    assert_eq!(world.ask(states), carried, "stop {nth}");
    let paid = "SELECT count(*), sum(amount) FROM settlement.payout WHERE outcome = 'completed'";
    assert_eq!(world.ask(paid), "1|450000", "stop {nth}");
    assert_eq!(events(&world, "batchFailed"), "1", "stop {nth}");
    assert_eq!(events(&world, "batchPaid"), "1", "stop {nth}");
    stopped
}

// Verifies: STL-010, STL-022, STL-024.
#[tokio::test]
async fn a_stop_at_every_step_carries_a_failed_payout_once() {
    let mut nth = 1;
    while stopped_while_carried(nth).await {
        nth += 1;
        assert!(nth < 90, "the boundaries do not end");
    }
    assert!(nth > 20, "only {nth}");
}
