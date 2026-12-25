// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Release, hand-over, escalation, comments and lists.

use kit_contract::shared::queue::QueuePriority;
use kit_contract::{Code, Module};
use kit_ids::{PrivateTextId, StaffId};
use operations::{HandOverItemRequest, ListQueueRequest, OpsApi, OpsItemState, op};

use crate::queue::{claim, put, write_as_the_module};
use crate::world::{ME, OTHER, THIRD, World, staff};

const NOTE: &str = "nte_01m8qedc00e008000000000001";

async fn hand_over(world: &World, person: &str, to: Option<&str>) -> Result<OpsItemState, String> {
    let request = HandOverItemRequest {
        item_id: Code::parse("a").unwrap(),
        to: to.map(|to| StaffId::parse(to).unwrap()),
        note: PrivateTextId::parse(NOTE).unwrap(),
    };
    let admitted = staff::<op::HandOverItem>(person, &["wallet.ops.queue.manage"]);
    let mut context = world.context();
    let module = &world.module;
    context
        .transaction_boxed(kit_db::Cause::operation("ops.HandOverItem"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                let done = module.hand_over_item(tx, admitted, request).await;
                let done = done.map(|a| a.item.state).map_err(|e| format!("{e:?}"));
                tx.only_if(done.is_ok())?;
                Ok::<_, kit_db::DbError>(done)
            })
        })
        .await
        .unwrap_or_else(|refused| Err(format!("{refused:?}")))
}

// Verifies: OPS-044.
#[tokio::test]
async fn an_item_is_handed_only_by_its_holder_to_someone_who_may_claim_it() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    claim(&world, ME, "a").await.unwrap();
    assert!(hand_over(&world, OTHER, Some(OTHER)).await.is_err());
    assert!(hand_over(&world, ME, Some(THIRD)).await.is_err());
    let holder = "SELECT claimed_by FROM operations.item";
    assert_eq!(world.db.ask(holder), ME);
    let state = hand_over(&world, ME, Some(OTHER)).await;
    assert_eq!(state, Ok(OpsItemState::Claimed));
    assert_eq!(world.db.ask(holder), OTHER);
    let change = "UPDATE operations.comment SET author = 'x'";
    assert!(write_as_the_module(&world, change).is_err());
    // A claim that has run out gives no right any more.
    let age = "UPDATE operations.item SET last_activity_at = now() - interval '6 minutes'";
    write_as_the_module(&world, age).unwrap();
    assert!(hand_over(&world, OTHER, None).await.is_err());
}

// Verifies: OPS-040, OPS-046.
#[tokio::test]
async fn a_list_shows_no_item_about_a_protected_record() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, true).await);
    assert!(put(&world, Module::Risk, "b", QueuePriority::Normal, false).await);
    *world.others.protected.lock().unwrap() = true;
    let request = ListQueueRequest {
        kind: None,
        state: None,
        cursor: None,
    };
    let admitted = staff::<op::ListQueue>(ME, &["wallet.ops.queue.work"]);
    let mut context = world.context();
    let listed = world
        .module
        .list_queue(&mut context, &admitted, request)
        .await
        .unwrap();
    assert_eq!(listed.items.len(), 1);
}
