// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::unused_async_trait_impl,
    reason = "a test may stop at a broken answer"
)]

mod airtime;
mod auto;
mod bills;
mod catalogue;
mod debits;
mod interface;
mod interface_debits;
mod interface_programs;
mod outlet;
mod parked;
mod paying;
mod privacy;
mod programs;
mod proofs;
mod prop;
mod saved;
mod shops;
mod stubs;
mod tokens;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, payments::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", payments::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'payment'"),
        "1"
    );
}
