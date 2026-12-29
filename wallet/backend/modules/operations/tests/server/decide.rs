// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Decisions: the claim, the second person, one effect and the deadlines.

use kit_contract::shared::queue::QueuePriority;
use kit_contract::{Code, Module};
use kit_ids::StaffChangeId;
use operations::{ApproveDecisionRequest, DecideItemRequest, OpsApi, OpsItemState, op};

use crate::queue::{claim, put, write_as_the_module};
use crate::world::{CHANGE, ME, OTHER, THIRD, World, staff, twice};

async fn decide(world: &World, person: &str, id: &str, decision: &str) -> Option<OpsItemState> {
    let version = format!("SELECT etag FROM operations.item WHERE id = '{id}'");
    let request = DecideItemRequest {
        item_id: Code::parse(id).unwrap(),
        decision: Code::parse(decision).unwrap(),
        reason: Code::parse("checked").unwrap(),
        etag: Code::parse(&world.db.ask(&version)).unwrap(),
        change_id: Some(StaffChangeId::parse(CHANGE).unwrap()),
    };
    let admitted = staff::<op::DecideItem>(person, &["wallet.ops.queue.work"]);
    let mut context = world.context();
    let module = &world.module;
    let done = module.decide_item(&mut context, &admitted, request).await;
    done.ok().map(|a| a.item.state)
}

async fn approve(world: &World, person: &str, etag: &str) -> Option<OpsItemState> {
    let request = ApproveDecisionRequest {
        item_id: Code::parse("a").unwrap(),
        etag: Code::parse(etag).unwrap(),
        change_id: StaffChangeId::parse(CHANGE).unwrap(),
        reason: Code::parse("checked").unwrap(),
    };
    let admitted = twice::<op::ApproveDecision>(person, &["wallet.ops.queue.approve"]);
    let mut context = world.context();
    let module = &world.module;
    let done = module
        .approve_decision(&mut context, &admitted, request)
        .await;
    done.ok().map(|a| a.item.state)
}

// Verifies: OPS-046.
#[tokio::test]
async fn the_maker_never_approves_and_two_approvals_have_one_effect() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    claim(&world, ME, "a").await.unwrap();
    let proposed = decide(&world, ME, "a", "release").await;
    assert_eq!(proposed, Some(OpsItemState::Proposed));
    let etag = world.db.ask("SELECT etag FROM operations.item");
    assert_eq!(approve(&world, ME, &etag).await, None);
    assert!(world.others.asked.lock().unwrap().is_empty());
    let (first, second) =
        tokio::join!(approve(&world, OTHER, &etag), approve(&world, THIRD, &etag));
    assert_eq!(
        usize::from(first.is_some()) + usize::from(second.is_some()),
        1
    );
    let asked = world.others.asked.lock().unwrap().clone();
    assert!(asked.iter().all(|key| key == CHANGE));
    let events = "SELECT count(*) FROM operations.kit_outbox";
    assert_eq!(world.db.ask(events), "1");
}

// Verifies: OPS-043, OPS-046.
// Example: OPS-046/a.
#[tokio::test]
async fn a_decision_needs_a_live_claim_and_is_never_judged_again_by_its_maker() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    claim(&world, ME, "a").await.unwrap();
    let age = "UPDATE operations.item SET last_activity_at = now() - interval '6 minutes'";
    write_as_the_module(&world, age).unwrap();
    assert_eq!(decide(&world, ME, "a", "hold").await, None);
    claim(&world, ME, "a").await.unwrap();
    *world.others.lost.lock().unwrap() = 1;
    // No answer of the owner: not shown as settled.
    let open = decide(&world, ME, "a", "hold").await;
    assert_eq!(open, Some(OpsItemState::Claimed));
    let done = decide(&world, ME, "a", "hold").await;
    assert_eq!(done, Some(OpsItemState::Decided));
    assert!(
        put(
            &world,
            Module::Risk,
            "again",
            QueuePriority::Critical,
            false
        )
        .await
    );
    let refused = claim(&world, ME, "again").await.unwrap_err();
    assert!(format!("{refused:?}").contains("WLT-2511"), "{refused:?}");
    let forced = format!(
        "UPDATE operations.item SET state = 'claimed', claimed_by = '{ME}', claimed_at = now(), \
         last_activity_at = now() WHERE id = 'again'"
    );
    assert!(write_as_the_module(&world, &forced).is_err());
}

// Verifies: OPS-050.
#[tokio::test]
async fn a_red_item_is_told_once() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    let late = "UPDATE operations.item SET deadline_at = now() - interval '1 minute'";
    write_as_the_module(&world, late).unwrap();
    for _ in 0..2 {
        let mut context = world.context();
        world.module.sweep(&mut context).await.unwrap();
    }
    let told = "SELECT count(*) FROM operations.kit_outbox";
    assert_eq!(world.db.ask(told), "1");
    let state = "SELECT state FROM operations.item";
    assert_eq!(world.db.ask(state), "escalated");
}
