// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

mod abroad;
mod acting;
mod check;
mod claims;
mod closing;
mod database;
mod engine;
mod interface;
mod kinds;
mod network;
mod outlet;
mod parked;
mod parts;
mod payees;
mod proofs;
mod prop;
mod recalls;
mod requests;
mod schedules;
mod schedules_outside;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, transfers::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", transfers::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'transfer'"),
        "1"
    );
}
