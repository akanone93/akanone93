// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What runs by itself each day: the alert for an unsigned checklist and the probe.

use crate::world::World;

// Verifies: OPS-090, QLT-044.
#[tokio::test]
async fn an_unsigned_checklist_is_told_once_and_one_probe_goes_each_minute() {
    let world = World::new().await;
    world.others.due.lock().unwrap().push("finance_operator");
    let mut context = world.context();
    world.module.tick(&mut context).await.unwrap();
    assert!(world.others.probes.lock().unwrap().is_empty());
    *world.others.live.lock().unwrap() = true;
    world.module.tick(&mut context).await.unwrap();
    world.module.tick(&mut context).await.unwrap();
    assert_eq!(
        *world.others.alerts.lock().unwrap(),
        ["ops.checklistUnsigned"]
    );
    let probes = world.others.probes.lock().unwrap().len();
    // Two rounds may fall in two minutes.
    let minutes = world.db.ask("SELECT count(*) FROM operations.probe");
    assert_eq!(probes.to_string(), minutes.trim());
}
