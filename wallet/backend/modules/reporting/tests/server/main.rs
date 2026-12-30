// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]
#![allow(clippy::arithmetic_side_effects, reason = "sums of a test")]
#![allow(clippy::indexing_slicing, clippy::panic, reason = "a test may stop")]
#![allow(
    clippy::disallowed_methods,
    reason = "a test stands for the request layer, which proves who calls"
)]

mod cash;
mod deliveries;
mod intake;
mod interface;
mod jobs;
mod read_model;
mod returns;
mod runs;
mod states;
mod suspicious;
mod world;
mod yearly;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, reporting::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", reporting::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world.count("SELECT count(*) FROM kit.modules WHERE name = 'report'"),
        1
    );
}
