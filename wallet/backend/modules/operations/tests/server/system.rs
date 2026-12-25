// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! System pages, training, and the repeating and stopping of jobs.

use kit_contract::{Code, EntityRef, Halt};
use operations::{GetSystemStateRequest, OpsApi, OpsError, RepeatJobRequest, op};

use crate::world::{ME, World, staff};

async fn state(world: &World, area: &str) -> Result<Vec<(String, bool)>, String> {
    let admitted = staff::<op::GetSystemState>(ME, &["wallet.ops.system.view"]);
    let request = GetSystemStateRequest {
        area: Some(Code::parse(area).unwrap()),
    };
    let mut context = world.context();
    let answer = world
        .module
        .get_system_state(&mut context, &admitted, request)
        .await
        .map_err(|refusal| format!("{refusal:?}"))?;
    Ok(answer
        .entries
        .iter()
        .map(|e| (e.state.as_str().to_owned(), e.seen_at.is_some()))
        .collect())
}

// Verifies: OPS-080, OPS-082, OPS-094.
// Example: OPS-094/a.
#[tokio::test]
async fn a_source_that_is_down_is_not_shown_as_healthy() {
    let world = World::new().await;
    *world.others.down.lock().unwrap() = true;
    let never = state(&world, "proofs").await.unwrap();
    assert_eq!(never, [("not_known".to_owned(), false)]);
    *world.others.down.lock().unwrap() = false;
    let live = state(&world, "proofs").await.unwrap();
    assert_eq!(live, [("sample".to_owned(), true)]);
    *world.others.down.lock().unwrap() = true;
    let gone = state(&world, "proofs").await.unwrap();
    assert_eq!(gone, [("not_known".to_owned(), true)]);
    assert!(state(&world, "database").await.is_err());
    let refused = format!("{:?}", OpsError::TrainingNotHere);
    let training = state(&world, "training").await.unwrap_err();
    assert!(training.contains(&refused), "{training}");
    *world.others.test_cell.lock().unwrap() = true;
    assert!(state(&world, "training").await.is_ok());
}

// Verifies: OPS-081.
#[tokio::test]
async fn a_repeat_without_an_answer_stays_unknown_and_is_recorded_once() {
    let world = World::new().await;
    let admitted = staff::<op::RepeatJob>(ME, &["wallet.ops.system.repeat"]);
    let request = RepeatJobRequest {
        job_id: EntityRef::parse("mov_01m8qedc00e008000000000001").unwrap(),
        reason: Code::parse("sample").unwrap(),
    };
    let mut context = world.context();
    *world.others.lost.lock().unwrap() = 3;
    let module = &world.module;
    let lost = module
        .repeat_job(&mut context, &admitted, request.clone())
        .await;
    assert!(matches!(lost, Err(Halt::Unknown(_))), "{lost:?}");
    let done = module.repeat_job(&mut context, &admitted, request).await;
    assert!(done.is_ok(), "{done:?}");
    let asked = world.others.asked.lock().unwrap().clone();
    assert!(asked.len() == 4 && asked.iter().all(|key| key == &asked[0]));
    let recorded = "SELECT count(*) FROM operations.audit WHERE action = 'ops.RepeatJob'";
    assert_eq!(world.db.ask(recorded), "1");
}
