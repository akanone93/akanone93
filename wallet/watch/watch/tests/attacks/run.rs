// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The run of the watch, a restart in the middle of a stop, and the snapshots of the parts.

use std::sync::Mutex;

use proofs::Object;
use wallet_verify::{Entry, Fault};
use wallet_watch::{Approved, Hands, Network, Settings, Surroundings};

use crate::records::{body, chain};
use crate::support::World;

#[derive(Default)]
struct Around {
    done: Mutex<Vec<String>>,
    covers: Mutex<usize>,
    releases: Vec<Approved>,
}

impl Hands for Around {
    fn carry_out(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        self.done.lock().unwrap().push(format!("{kind} {subject}"));
        Ok(())
    }
}

impl Network for Around {
    fn cut_off(&self, part: &str) -> Result<(), Fault> {
        self.done.lock().unwrap().push(format!("cut {part}"));
        Ok(())
    }
}

impl Surroundings for Around {
    fn cover(&self, batches: &[String]) -> Result<(), Fault> {
        *self.covers.lock().unwrap() += batches.len();
        Ok(())
    }
    fn releases(&self) -> Result<Vec<Approved>, Fault> {
        Ok(self.releases.clone())
    }
}

/// A chain of `part` that says it uses snapshot `number`, if any.
async fn uses(world: &World, part: &str, number: Option<u32>) {
    let chain = chain("i1");
    let build = "aa".repeat(32);
    let head = world.watch.record_head(part, &chain).await.unwrap();
    let start = body(part, &chain, "start", "program.start", "none", &build);
    let mut all = vec![Entry::after(head, start).unwrap()];
    if let Some(number) = number {
        let text = body(part, &chain, "config", "config.Snapshot", "none", &build);
        let mut object = Object::read(text.as_bytes(), 65_536).unwrap();
        object
            .put("number", proofs::Value::Text(number.to_string()))
            .unwrap();
        let last = &all[0];
        let next = Entry::after((last.seq, last.hash().unwrap()), object.write()).unwrap();
        all.push(next);
    }
    world.watch.records(part, &chain, &all).await.unwrap();
}

// Verifies: CFG-049.
// Example: CFG-049/a.
#[tokio::test]
async fn a_part_on_an_old_or_unknown_snapshot_is_found() {
    let world = World::new(Settings::default()).await;
    world
        .owner
        .batch_execute("INSERT INTO watch.release VALUES (repeat('aa', 32))")
        .await
        .unwrap();
    for (part, number) in [
        ("engine", Some(2)),
        ("api", Some(1)),
        ("people", Some(7)),
        ("jobs", None),
    ] {
        uses(&world, part, number).await;
    }
    world
        .owner
        .batch_execute("UPDATE watch.record SET received_at = received_at - interval '1 hour' WHERE part = 'jobs'")
        .await
        .unwrap();
    let approved = [
        Approved {
            number: 1,
            from_ms: 1,
        },
        Approved {
            number: 2,
            from_ms: 2,
        },
    ];
    world.watch.compare_snapshots(&approved).await.unwrap();
    let found = "SELECT kind || ' ' || subject FROM watch.finding WHERE kind LIKE 'snapshot%'";
    assert_eq!(
        world.text(found).await,
        "snapshot_old part:api,snapshot_old part:jobs,snapshot_unknown part:people"
    );
}

// Verifies: SAF-030, SAF-062.
#[tokio::test]
async fn a_restart_in_the_middle_of_a_stop_loses_nothing_and_orders_once() {
    let settings = Settings {
        stop_ack: 0,
        ..Settings::default()
    };
    let world = World::new(settings).await;
    world
        .owner
        .batch_execute("INSERT INTO watch.release VALUES (repeat('aa', 32))")
        .await
        .unwrap();
    uses(&world, "people", Some(1)).await;
    // The watch ends after it has stored what it found and before it has ordered the stop.
    world
        .owner
        .batch_execute(
            "INSERT INTO watch.finding (kind, subject) VALUES ('uncaused_change', 'part:people')",
        )
        .await
        .unwrap();
    let around = Around {
        releases: vec![Approved {
            number: 1,
            from_ms: 1,
        }],
        ..Around::default()
    };
    // Nothing of a tick is held in memory: the first one of a new program does the same.
    let World { watch, owner, .. } = world;
    watch.tick(&around).await;
    watch.tick(&around).await;
    let orders =
        "SELECT count(*) FROM watch.stop_order WHERE scope = 'part:people' AND action = 'stop'";
    assert_eq!(
        owner.query_one(orders, &[]).await.unwrap().get::<_, i64>(0),
        1
    );
    let done = around.done.lock().unwrap().clone();
    assert!(done.contains(&"cut people".to_owned()), "{done:?}");
    assert_eq!(
        done.iter().filter(|d| *d == "replace part:people").count(),
        1,
        "{done:?}"
    );
    let served = watch.orders(0).await.unwrap();
    assert_eq!(served.len(), 1);
    watch.confirm(1, "people").await.unwrap();
    assert_eq!(watch.enforce(&around).await.unwrap(), Vec::<String>::new());
}
