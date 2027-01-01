// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database process dies while a program works. Alone in its file: every test of one program
//! shares the server.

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
use std::time::Duration;

use scene::scene;

/// Kills a process of the server without a word. The server ends every connection, throws its
/// memory away and reads what was stored.
fn kill_the_database() {
    let server = format!("wallet-testdb-{}", std::process::id());
    let kill = ["exec", &server, "pkill", "-9", "-f", "checkpointer"];
    assert!(
        Command::new("docker")
            .args(kill)
            .status()
            .unwrap()
            .success()
    );
}

// Verifies: QLT-031, TRS-011 (F). Fault: F-05, without the second copy. The database dies when
// `risk` has just answered: the program lives on, finds the step not done, asks with the same key
// again and notes it once.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_survives_the_end_of_the_database_process() {
    let scene = scene(|count| {
        if count == 0 {
            kill_the_database();
        }
    })
    .await;
    let mut program = scene.installation.start();
    let started = scene.db.ask("SELECT pg_postmaster_start_time()::text");
    scene.stop();
    while scene.risk.asked("SetProtection").is_empty() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // While the server reads its log, it refuses everybody.
    let state = || {
        let asked = ["SELECT state FROM trust.stop_step"];
        scene.db.psql("postgres", &asked).unwrap_or_default()
    };
    let mut done = false;
    for _ in 0..600 {
        done = state().contains("done");
        if done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(done, "not within a minute");
    assert!(program.0.try_wait().unwrap().is_none(), "the program ended");
    assert!(scene.installation.ready(), "it serves again");
    let now = scene.db.ask("SELECT pg_postmaster_start_time()::text");
    assert_eq!(now, started, "the same server, with new processes");
    let asked = scene.risk.asked("SetProtection");
    assert!(asked.len() <= 2, "{asked:?}");
    assert!(
        asked.iter().all(|one| one == &asked[0]),
        "for the same stop"
    );
}
