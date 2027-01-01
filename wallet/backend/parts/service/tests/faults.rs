// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Faults around a running program: a machine that is suddenly gone, and a bad network to the
//! database. What a person has asked for is carried out all the same, and never counts as done
//! before somebody has answered that it is.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::format_collect,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "harness/scene.rs"]
mod scene;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

use harness::free_port;
use scene::scene;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

// Verifies: QLT-022, TRS-011 (F). Fault: F-03. The machine is gone while `risk` is being asked:
// its connections stay open and say nothing, as after a power cut. The instance on the other
// machine carries the step out.
#[tokio::test(flavor = "multi_thread")]
async fn the_work_of_a_machine_that_is_gone_is_done_by_the_other_within_30_s() {
    let gone = Arc::new(AtomicU32::new(0));
    let holder = Arc::clone(&gone);
    let scene = scene(move |count| {
        let id = holder.load(Ordering::SeqCst);
        if count == 0 && id != 0 {
            let id = id.to_string();
            let done = Command::new("kill").args(["-STOP", &id]).status().unwrap();
            assert!(done.success());
        }
    })
    .await;
    let first = scene.installation.start();
    gone.store(first.0.id(), Ordering::SeqCst);
    scene.stop();
    while scene.risk.asked("SetProtection").is_empty() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_ne!(scene.state(), "done", "nobody has heard the answer");
    let ports = [
        ("server.listen", free_port().to_string()),
        ("server.health", free_port().to_string()),
    ];
    let _second = scene.instance("second", &ports);
    scene.until_done(Duration::from_secs(30)).await;
    let asked = scene.risk.asked("SetProtection");
    assert_eq!(asked.len(), 2, "asked again, for the same stop: {asked:?}");
    assert_eq!(asked[0], asked[1]);

    // The machine comes back with its old work in hand: nothing is undone.
    let id = first.0.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-CONT", &id])
            .status()
            .unwrap()
            .success()
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(scene.state(), "done");
}

/// Passes bytes on in one direction, 150 ms late; each twentieth piece is lost once and comes
/// 300 ms later, as TCP repeats it.
async fn late(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    pieces: Arc<AtomicUsize>,
) {
    let (send, mut due) = tokio::sync::mpsc::channel::<(tokio::time::Instant, Vec<u8>)>(1024);
    let write = async {
        while let Some((at, bytes)) = due.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
    };
    let read = async move {
        loop {
            let mut bytes = Vec::with_capacity(65_536);
            if !matches!(from.read_buf(&mut bytes).await, Ok(1..)) {
                return;
            }
            let lost = pieces.fetch_add(1, Ordering::SeqCst) % 20 == 19;
            let wait = Duration::from_millis(if lost { 450 } else { 150 });
            if send
                .send((tokio::time::Instant::now() + wait, bytes))
                .await
                .is_err()
            {
                return;
            }
        }
    };
    tokio::join!(read, write);
}

/// An address that leads to this one over a bad network.
async fn bad_network(to: String, pieces: Arc<AtomicUsize>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let server = TcpStream::connect(&to).await.unwrap();
            let (from_client, to_client) = client.into_split();
            let (from_server, to_server) = server.into_split();
            tokio::spawn(late(from_client, to_server, Arc::clone(&pieces)));
            tokio::spawn(late(from_server, to_client, Arc::clone(&pieces)));
        }
    });
    address
}

// Verifies: TRS-011 (F). Fault: F-19. 300 ms for each question to the database and every twentieth
// piece lost: the program starts, and a stop is carried out once, only later.
#[tokio::test(flavor = "multi_thread")]
async fn over_a_bad_network_the_work_ends_right_only_later() {
    let scene = scene(|_| ()).await;
    let pieces = Arc::new(AtomicUsize::new(0));
    let far = bad_network(harness::database_address(), Arc::clone(&pieces)).await;
    let _one = scene.instance("far", &[("database.address", far)]);
    scene.stop();
    scene.until_done(Duration::from_secs(150)).await;
    assert_eq!(scene.risk.asked("SetProtection").len(), 1);
    assert!(pieces.load(Ordering::SeqCst) > 20, "no piece was lost");
}
