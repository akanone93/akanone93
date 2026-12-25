// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way of the signals to the monitoring of the institution.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use wallet_verify::{Entry, Fault};
use wallet_watch::{MonitoringTarget, Settings};

use crate::records::{body, chain};
use crate::support::World;

const UP: u8 = 0;
const DOWN: u8 = 1;
const SILENT: u8 = 2;
/// Takes a message and loses the answer.
const LOSES: u8 = 3;
const PATIENCE: Duration = Duration::from_millis(200);

#[derive(Default)]
struct Monitoring {
    mode: AtomicU8,
    frames: Mutex<Vec<String>>,
}

impl MonitoringTarget for Monitoring {
    async fn send(&self, frame: &[u8]) -> Result<(), Fault> {
        match self.mode.load(Ordering::SeqCst) {
            DOWN => return Err(Fault::Store),
            SILENT => std::future::pending().await,
            _ => {}
        }
        let text = String::from_utf8(frame.to_vec()).unwrap();
        self.frames.lock().unwrap().push(text);
        if self.mode.load(Ordering::SeqCst) == LOSES {
            return Err(Fault::Store);
        }
        Ok(())
    }
}

impl Monitoring {
    fn findings(&self) -> Vec<serde_json::Value> {
        let frames = self.frames.lock().unwrap();
        frames
            .iter()
            .map(|frame| {
                let (length, message) = frame.split_once(' ').unwrap();
                assert_eq!(length.parse::<usize>().unwrap(), message.len());
                serde_json::from_str(message.get(message.find('{').unwrap()..).unwrap()).unwrap()
            })
            .collect()
    }
}

/// Signals of one instance, after those that it has sent.
async fn told(world: &World, codes: &[&str]) {
    let chain = chain("i1");
    let mut head = world.watch.record_head("engine", &chain).await.unwrap();
    let mut entries = Vec::new();
    let build = "aa".repeat(32);
    let start = (head.0 == 0).then_some(("start", "program.start"));
    for (kind, op) in start
        .into_iter()
        .chain(codes.iter().map(|code| ("signal", *code)))
    {
        let body = body("engine", &chain, kind, op, "none", &build);
        let entry = Entry::after(head, body).unwrap();
        head = (entry.seq, entry.hash().unwrap());
        entries.push(entry);
    }
    world
        .watch
        .records("engine", &chain, &entries)
        .await
        .unwrap();
}

// Verifies: SCR-121.
// Example: SCR-121/a.
#[tokio::test(flavor = "multi_thread")]
async fn signals_wait_while_the_target_is_away_and_then_arrive_in_order() {
    let world = World::new(Settings::default()).await;
    let target = Monitoring::default();
    let codes: Vec<&str> = ["call_refused", "key_refused"].repeat(100);
    for mode in [SILENT, DOWN] {
        target.mode.store(mode, Ordering::SeqCst);
        told(&world, &codes).await;
        let away = world.watch.forward(&target, PATIENCE).await;
        assert_eq!(away, Err(Fault::Store));
    }
    // Nobody waits for the target, and nothing that has not left can be removed or unsent.
    target.mode.store(UP, Ordering::SeqCst);
    let watch = crate::support::connect(world.port, "wallet_watch", &books(&world).await).await;
    for attack in [
        "DELETE FROM watch.signal_out",
        "UPDATE watch.signal_out SET entry = 'x'",
    ] {
        assert!(watch.execute(attack, &[]).await.is_err(), "{attack}");
    }
    assert_eq!(world.watch.forward(&target, PATIENCE).await, Ok(400));
    let found = target.findings();
    let numbers: Vec<u64> = found
        .iter()
        .map(|f| {
            let uid = f["finding_info"]["uid"].as_str().unwrap();
            uid.rsplit(':').next().unwrap().parse().unwrap()
        })
        .collect();
    assert_eq!(numbers, (2..=401).collect::<Vec<u64>>());
    assert_eq!(found[0]["class_uid"], 2004);
    assert_eq!(found[0]["finding_info"]["title"], "call_refused");
    let back = watch.execute("UPDATE watch.signal_out SET sent_at = NULL", &[]);
    assert!(back.await.is_err());
}

async fn books(world: &World) -> String {
    world.text("SELECT current_database()").await
}

// Verifies: SCR-121.
#[tokio::test(flavor = "multi_thread")]
async fn each_signal_leaves_once_and_a_repeat_is_marked() {
    let world = World::new(Settings::default()).await;
    let target = Monitoring::default();
    told(&world, &["call_replayed"; 250]).await;
    let (a, b) = tokio::join!(
        world.watch.forward(&target, PATIENCE),
        world.watch.forward(&target, PATIENCE)
    );
    assert_eq!(a.unwrap() + b.unwrap(), 250);
    let uids: BTreeSet<String> = target
        .findings()
        .iter()
        .map(|f| f["finding_info"]["uid"].to_string())
        .collect();
    assert_eq!(uids.len(), 250);
    // The target takes a message and its answer is lost: it comes again, marked.
    told(&world, &["key_refused"]).await;
    target.mode.store(LOSES, Ordering::SeqCst);
    assert_eq!(
        world.watch.forward(&target, PATIENCE).await,
        Err(Fault::Store)
    );
    target.mode.store(UP, Ordering::SeqCst);
    assert_eq!(world.watch.forward(&target, PATIENCE).await, Ok(1));
    let all = target.findings();
    let (lost, again) = (&all[all.len() - 2], &all[all.len() - 1]);
    assert_eq!(lost["finding_info"]["uid"], again["finding_info"]["uid"]);
    assert!(lost["unmapped"]["repeat"].is_null());
    assert_eq!(again["unmapped"]["repeat"], "true");
}
