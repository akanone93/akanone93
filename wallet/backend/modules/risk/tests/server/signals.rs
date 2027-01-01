// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signals: windows, midnight, many payments at once, and events that come twice.

use kit_contract::{Declared, Wire};
use kit_money::Instant;
use risk::{Observation, RiskApi, RiskOutcome, op};

use crate::world::{OTHER, PARTY, World, payment, rule};

const HOLD: &str = r#""decision":"hold""#;

/// The count and sum of `out` in a window of seconds at a moment, by day buckets in UTC+3.
fn read(world: &World, window: u32, at: &str) -> String {
    world.db.ask(&format!(
        "SELECT string_agg(value::text, ',' ORDER BY place) FROM risk.signal_values(
         ARRAY['out','out'], ARRAY['k','k'], ARRAY[{window},{window}]::bigint[],
         ARRAY['count','sum'], '{at}', 10800, 1000)"
    ))
}

fn instant(text: &str) -> Instant {
    Instant::parse(&text.replace('Z', ".000Z")).unwrap()
}

async fn paid(world: &World, source: &str, at: &str, amount: i64) {
    let at = instant(at);
    let act = Observation::Act {
        source,
        code: "out",
        key: "k",
        at,
        amount,
        value: "p",
    };
    world.observe(act).await;
}

// Verifies: RSK-011, RSK-012, RSK-014.
// Example: RSK-011/a.
#[tokio::test]
async fn windows_are_the_same_before_and_after_folding() {
    let world = World::new(&[]).await;
    paid(&world, "a", "2026-12-01T10:00:30Z", 1).await;
    paid(&world, "b", "2026-12-01T10:05:10Z", 2).await;
    paid(&world, "c", "2026-12-01T10:10:20Z", 4).await;
    // Over midnight of the institution (21:00 UTC), and the same event twice.
    paid(&world, "d", "2026-12-01T20:59:00Z", 8).await;
    paid(&world, "d", "2026-12-01T20:59:00Z", 8).await;
    paid(&world, "e", "2026-12-01T21:01:00Z", 16).await;
    let check = || {
        assert_eq!(read(&world, 600, "2026-12-01T10:10:20Z"), "3,7");
        assert_eq!(read(&world, 600, "2026-12-01T10:11:05Z"), "2,6");
        assert_eq!(read(&world, 600, "2026-12-01T21:01:00Z"), "2,24");
        assert_eq!(read(&world, 86_400, "2026-12-01T21:01:00Z"), "5,31");
        assert_eq!(read(&world, 604_800, "2026-12-01T21:01:00Z"), "5,31");
    };
    check();
    let mut ctx = world.context();
    let before = instant("2026-12-02T00:00:00Z");
    assert_eq!(world.module.fold(&mut ctx, before, 3).await.unwrap(), 3);
    assert_eq!(world.module.fold(&mut ctx, before, 100).await.unwrap(), 2);
    check();
    // Taken back after folding, and a second time.
    world.observe(Observation::TakenBack { source: "d" }).await;
    world.observe(Observation::TakenBack { source: "d" }).await;
    assert_eq!(read(&world, 86_400, "2026-12-01T21:01:00Z"), "4,23");
}

// Verifies: RSK-012, RSK-013.
// Example: RSK-013/a.
#[tokio::test(flavor = "multi_thread")]
async fn payments_cut_small_and_sent_at_once_are_all_counted() {
    let total = r#"{"field":"out_sum@24h","operator":"above","value":500}"#;
    let world = World::new(&[rule("split", total, HOLD, 1)]).await;
    // Each from another phone, two at a time.
    let phone = |n: u32| {
        let mut request = payment(n, 100, OTHER);
        request["deviceId"] = format!("dev_01m8qedc00e0080000000{n:05}").into();
        request
    };
    let mut allowed = 0;
    for pair in 0..4_u32 {
        let (first, second) = (phone(pair * 2), phone(pair * 2 + 1));
        let (a, b) = tokio::join!(
            world.outcome(pair * 2, &first),
            world.outcome(pair * 2 + 1, &second)
        );
        allowed += [a, b].iter().filter(|o| **o == RiskOutcome::Allow).count();
    }
    assert_eq!(allowed, 5);
    // A second ask for a movement with another amount is refused, not counted as the first.
    let changed = <op::Decide as Declared>::Request::accept(payment(0, 99_999, OTHER)).unwrap();
    let asked = crate::world::admitted::<op::Decide>(kit_contract::Caller::System, 99, &[]);
    let mut ctx = world.context();
    let end = world
        .module
        .decide(&mut ctx, &asked, changed)
        .await
        .unwrap_err();
    assert!(format!("{end:?}").contains("WLT-0002"), "{end:?}");
    // A refused movement leaves the signals.
    let source = payment(0, 100, OTHER)["subjectId"]
        .as_str()
        .unwrap()
        .to_owned();
    world
        .observe(Observation::TakenBack { source: &source })
        .await;
    let left = "SELECT sum(n) FROM risk.pending WHERE code = 'out'";
    assert_eq!(world.db.ask(left), "7");
}

// Verifies: RSK-015.
// Example: RSK-015/a.
#[tokio::test]
async fn a_signal_is_unknown_while_events_are_behind() {
    let count = r#"{"field":"out_count@1h","operator":"at_least","value":1}"#;
    let strict =
        rule("count", count, HOLD, 1).replace("\"mode\"", "\"when_unknown\":\"match\",\"mode\"");
    let loose = rule("lax", count, r#""decision":"refuse""#, 2);
    let world = World::new(&[strict, loose]).await;
    world.tamper("UPDATE risk.feed SET up_to = transaction_timestamp() - interval '90 s'");
    // Unknown: only the rule that matches then does.
    assert_eq!(
        world.outcome(1, &payment(1, 9, PARTY)).await,
        RiskOutcome::Hold
    );
    let record = world.db.ask("SELECT record FROM risk.decision");
    assert!(
        record.contains("out_count.1h") && !record.contains("lax"),
        "{record}"
    );
    // Staff learn it from the background work, and no longer once the events are there.
    world.upkeep().await;
    assert_eq!(*world.around.behind.lock().unwrap(), 1);
    world.tamper("UPDATE risk.feed SET up_to = transaction_timestamp()");
    world.upkeep().await;
    assert_eq!(*world.around.behind.lock().unwrap(), 1);
}
