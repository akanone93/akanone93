// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The finder, the genuine check and reports of closed outlets, as anybody may ask them.

use kit_contract::{Approval, Caller};
use serde_json::{Value, json};

use crate::seed;
use crate::shifts::etb;
use crate::world::{ME, World};

async fn ask(world: &World, name: &str, key: u32, request: Value) -> Result<Value, String> {
    let ask = World::ask(name, Caller::Customer, &[Approval::None]);
    world.send(ask, name, key, request).await
}

async fn found(world: &World) -> Value {
    let request = json!({"latitude": "9.0100", "longitude": "38.7600"});
    ask(world, "FindOutlets", 1, request).await.unwrap()
}

async fn tended(world: &World) {
    world.module.tend(&mut world.context(), 50).await.unwrap();
}

// Verifies: AGT-100.
#[tokio::test]
async fn the_finder_shows_a_class_of_cash_that_follows_nothing_at_once() {
    let world = World::new().await;
    world.network();
    world.by_hand(&[seed::shift_row(1, ME)]);
    tended(&world).await;
    let first = found(&world).await;
    let shown = &first["outlets"][0]["cashClass"];
    assert_eq!(shown, "AGENT_CASH_CLASS_LIMITED", "{first}");
    let text = first.to_string();
    for hidden in [
        "2000",
        "pty_",
        "agt_",
        "wal_",
        &etb(2000)["minorUnits"].to_string(),
    ] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    // The cash changes; asking again and again shows the same until the class is renewed.
    world.by_hand(&[format!(
        "INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id) \
         VALUES ('00000000-0000-4000-8000-000000000001', '{}', 'service_in', 900000, \
         'mov_01m8qedc00e008000000000001')",
        seed::outlet(1)
    )]);
    tended(&world).await;
    assert_eq!(found(&world).await, first);
    world.by_hand(&["UPDATE agents.outlet SET cash_level_at = '2026-12-01T08:00:00Z'".to_owned()]);
    tended(&world).await;
    let later = found(&world).await;
    assert_eq!(later["outlets"][0]["cashClass"], "AGENT_CASH_CLASS_YES");
    // The agent's own switch counts at once, and only downwards.
    world.by_hand(&["UPDATE agents.outlet SET cash_class = 'no'".to_owned()]);
    let switched = found(&world).await;
    assert_eq!(switched["outlets"][0]["cashClass"], "AGENT_CASH_CLASS_NO");
    let far = json!({"latitude": "12.5", "longitude": "38.7600"});
    let none = ask(&world, "FindOutlets", 2, far).await.unwrap();
    assert!(none["outlets"].is_null(), "{none}");
    let kept = "SELECT count(*) FROM agents.request";
    assert_eq!(world.db.ask(kept), "0", "nothing of the searcher is kept");
}

// Verifies: AGT-103, AGT-102.
#[tokio::test]
async fn one_person_reporting_many_times_marks_nothing() {
    let world = World::new().await;
    world.network();
    let report = json!({"outletNumber": "1000009", "reasonCode": "shut"});
    let first = ask(&world, "ReportOutlet", 1, report.clone()).await;
    assert_eq!(first, Ok(json!({"counted": true})));
    for key in 2..6 {
        let again = ask(&world, "ReportOutlet", key, report.clone()).await;
        assert_eq!(again, Ok(json!({})), "not counted");
    }
    tended(&world).await;
    let open = found(&world).await;
    assert_eq!(open["outlets"][0]["state"], "AGENT_OUTLET_STATE_OPEN");
    let outlet = seed::outlet(1);
    for other in [
        "pty_01jv000000e00800000000000v",
        "pty_01jv000000e00800000000000w",
    ] {
        world.by_hand(&[format!(
            "INSERT INTO agents.closed_report (outlet_id, party_id, reason_code, at) VALUES \
             ('{outlet}', '{other}', 'shut', '2026-12-01T09:00:00Z')"
        )]);
    }
    tended(&world).await;
    tended(&world).await;
    let marked = found(&world).await;
    let state = &marked["outlets"][0]["state"];
    assert_eq!(state, "AGENT_OUTLET_STATE_CLOSED_TEMPORARILY");
    let calls = world.outside.state().calls.clone();
    let reviews = calls
        .iter()
        .filter(|c| c.contains("reported closed"))
        .count();
    assert_eq!(reviews, 1);
    let unknown = json!({"outletNumber": "1000000", "reasonCode": "shut"});
    let refused = ask(&world, "ReportOutlet", 7, unknown).await;
    assert_eq!(refused, Err("WLT-2064".to_owned()));
}
