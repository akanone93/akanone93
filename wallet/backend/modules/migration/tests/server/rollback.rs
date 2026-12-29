// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Pause, load, failed batches and rollback.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use migration::Progress;
use serde_json::json;

use crate::flow::{FILES, totals};
use crate::owners::Gate;
use crate::world::{APPROVER, FINANCE, PREPARER, World};

async fn ready() -> (World, String) {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.live.state.lock().unwrap().safeguarded = totals().to_vec();
    (world, run)
}

async fn drive(world: &World) {
    world.module.drive(&mut world.context()).await.unwrap();
}

// Verifies: MIG-051, MIG-052.
// Example: MIG-051/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_in_the_middle_of_a_posting_repeats_nothing() {
    let (world, run) = ready().await;
    let id = json!({"runId": run});
    world.settings.busy.store(true, Ordering::SeqCst);
    assert_eq!(world.execute(&run).await, Ok(Progress::Waiting));
    assert_eq!(world.live.state.lock().unwrap().writes, 0, "no room");
    world.settings.busy.store(false, Ordering::SeqCst);
    let gate = Gate::default();
    world.live.state.lock().unwrap().gate = Some(Arc::clone(&gate));
    let pause = async {
        gate.0.notified().await;
        world.ok(PREPARER, "PauseRun", id.clone()).await;
        gate.1.notify_one();
    };
    let (done, ()) = tokio::join!(world.execute(&run), pause);
    assert_eq!(done, Ok(Progress::Paused));
    let writes = world.live.state.lock().unwrap().writes;
    drive(&world).await;
    assert_eq!(world.live.state.lock().unwrap().writes, writes);
    assert_eq!(world.shown(&run).await["state"], "running");
    world.ok(PREPARER, "ResumeRun", id).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let live = world.live.state.lock().unwrap();
    assert_eq!((live.journals.len(), live.objects.len()), (2, 5));
}

// Verifies: MIG-054.
#[tokio::test]
async fn a_batch_that_fails_its_attempts_fails_the_run_and_names_its_lines() {
    let (world, run) = ready().await;
    world.live.state.lock().unwrap().lost = 3;
    assert_eq!(world.execute(&run).await, Ok(Progress::Waiting));
    assert_eq!(world.execute(&run).await, Ok(Progress::Waiting));
    assert_eq!(world.execute(&run).await, Ok(Progress::Failed));
    let errors = world
        .ok(APPROVER, "GetErrorFile", json!({"runId": run}))
        .await;
    assert!(errors.to_string().contains("batch_failed"), "{errors}");
    assert_eq!(world.db.ask("SELECT count(*) FROM migration.imported"), "5");
    world.ok(PREPARER, "ResumeRun", json!({"runId": run})).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    assert_eq!(world.live.state.lock().unwrap().journals.len(), 2);
}

// Verifies: MIG-053.
// Example: MIG-053/a.
#[tokio::test]
async fn a_rollback_takes_nothing_from_a_customer_who_moved_money() {
    let (world, run) = ready().await;
    let id = json!({"runId": run});
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    world.live.state.lock().unwrap().moved = true;
    let asked = world.ask(APPROVER, "RollbackRun", id.clone()).await;
    assert_eq!(asked, Err("WLT-2608".into()));
    // Money that is moved between the request and the work also stops it.
    world.live.state.lock().unwrap().moved = false;
    world.ok(APPROVER, "RollbackRun", id.clone()).await;
    world.live.state.lock().unwrap().moved = true;
    assert!(world.module.drive(&mut world.context()).await.is_err());
    {
        let live = world.live.state.lock().unwrap();
        assert!(live.reversed.is_empty() && live.removed.is_empty());
    }
    world.live.state.lock().unwrap().moved = false;
    world.sign(APPROVER, &run).await.unwrap();
    world.sign(FINANCE, &run).await.unwrap();
    world.ok(APPROVER, "AcceptRun", id.clone()).await;
    let asked = world.ask(FINANCE, "RollbackRun", id).await;
    assert_eq!(asked, Err("WLT-2608".into()));
}

// Verifies: MIG-013, MIG-041, MIG-053.
#[tokio::test]
async fn a_rollback_reverses_every_balance_also_one_whose_answer_was_lost() {
    let (world, run) = ready().await;
    let id = json!({"runId": run});
    world.live.state.lock().unwrap().lost = 1;
    assert_eq!(world.execute(&run).await, Ok(Progress::Waiting));
    world.ok(APPROVER, "RollbackRun", id.clone()).await;
    // A run that is rolled back is neither accepted nor paused.
    assert!(world.ask(PREPARER, "PauseRun", id).await.is_err());
    drive(&world).await;
    drive(&world).await;
    assert_eq!(world.shown(&run).await["state"], "rolled_back");
    {
        let live = world.live.state.lock().unwrap();
        assert_eq!((live.journals.len(), live.reversed.len()), (2, 2));
        assert_eq!(live.removed.len(), 5);
    }
    // The same files are taken over anew, into new objects.
    let again = world.approved(&FILES, &totals()).await;
    assert_eq!(world.execute(&again).await, Ok(Progress::Compared));
    let live = world.live.state.lock().unwrap();
    assert_eq!((live.journals.len(), live.objects.len()), (4, 10));
}
