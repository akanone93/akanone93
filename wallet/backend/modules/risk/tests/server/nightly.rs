// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The time limit of a fraud report and the nightly recheck of decisions.

use kit_ids::Instant;
use serde_json::json;

use crate::faults::PAYEE;
use crate::world::{OTHER, World, payment, rule};

const ANNA: &str = crate::staff::ANNA;

fn day_start(world: &World) -> Instant {
    let text = world.db.ask(
        "SELECT to_char(date_trunc('day', min(at) AT TIME ZONE 'UTC'),
            'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') FROM risk.decision",
    );
    Instant::parse(&text).unwrap()
}

// Verifies: RSK-110.
// Example: RSK-110/a.
#[tokio::test]
async fn a_decision_or_its_facts_changed_later_is_reported_by_the_recheck() {
    let over = r#"{"field":"amount","operator":"at_least","value":500}"#;
    let world = World::new(&[rule("large", over, r#""decision":"hold""#, 500)]).await;
    for (key, amount) in [(1, 100), (2, 900), (3, 700)] {
        world.decide(key, &payment(key, amount, PAYEE)).await;
    }
    let mut ctx = world.context();
    let day = day_start(&world);
    let clean = world.module.recheck(&mut ctx, day, [7; 32]).await.unwrap();
    // The share is at least one decision of the day.
    assert_eq!((clean.checked, clean.differing.len()), (1, 0));
    // Only the owner of the database can get past the rule that decisions are never changed.
    world.tamper("ALTER TABLE risk.decision DISABLE TRIGGER USER");
    world.tamper("UPDATE risk.decision SET decision = 'allow'");
    world.tamper(
        "UPDATE risk.decision SET facts = replace(facts, '\"amount\":900', '\"amount\":9')",
    );
    // Whatever root the watch published, every changed payment above the limit differs; the
    // small one agrees.
    let mut seen = std::collections::BTreeSet::new();
    for byte in 0..24 {
        let found = world
            .module
            .recheck(&mut ctx, day, [byte; 32])
            .await
            .unwrap();
        seen.extend(found.differing);
    }
    assert_eq!(seen.len(), 2);
    assert!(!world.around.suspect.lock().unwrap().is_empty());
}

// Verifies: RSK-104.
#[tokio::test]
async fn a_confirmed_fraud_alerts_until_the_report_is_sent() {
    let world = World::new(&[]).await;
    let id = world.fraud(1, OTHER).await;
    assert_eq!(world.claim(2, "fraud", ANNA).await, "done");
    let done = world
        .decide_on(3, "fraud", (ANNA, None), ("DECIDE", "CONFIRMED"), json!({}))
        .await;
    assert_eq!(done, "done");
    let row = "SELECT count(*) FROM risk.fraud_deadline WHERE alert_at <= due_at";
    assert_eq!(world.db.ask(row), "1");
    let mut ctx = world.context();
    for _ in 0..2 {
        world.module.keep_up(&mut ctx).await.unwrap();
    }
    assert_eq!(world.around.report_due.lock().unwrap().len(), 2);
    world.denied(
        "UPDATE risk.fraud_deadline SET alert_at = 'infinity'",
        "",
        "",
    );
    world.denied("DELETE FROM risk.fraud_deadline", "", "");
    for _ in 0..2 {
        let sent = world.module.fraud_report_sent(&mut ctx, &id, "rpt_1");
        sent.await.unwrap();
    }
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(world.around.report_due.lock().unwrap().len(), 2);
}
