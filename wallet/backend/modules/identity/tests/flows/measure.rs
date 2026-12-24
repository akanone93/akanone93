// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How long the end of a sign-in on a trusted phone takes against a real database. Run by hand:
//! `cargo test -p identity --release --test flows measure -- --ignored --nocapture`.

use std::time::Instant;

use crate::phone::{begin, complete, finger, trusted};
use crate::world::World;

// Verifies: IDN-030.
#[expect(
    clippy::print_stdout,
    reason = "the measurement is read from the output"
)]
#[tokio::test]
#[ignore = "a measurement, not a check"]
async fn measure_a_sign_in() {
    let world = World::new().await;
    let phone = trusted(&world);
    let world = world.settle(identity::Settings {
        phone_attempts: i32::MAX,
        ..identity::Settings::default()
    });
    let mut times = Vec::new();
    for _ in 0..500 {
        let (session, until) = begin(&world).await;
        let evidence = finger(&phone.approval_key, session, until);
        let started = Instant::now();
        complete(&world, session, evidence).await.unwrap();
        times.push(started.elapsed());
    }
    times.sort();
    println!(
        "p50 {:?} p95 {:?} p99 {:?} of {}",
        times[249],
        times[474],
        times[494],
        times.len()
    );
}
