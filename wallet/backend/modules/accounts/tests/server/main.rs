// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::cloned_instead_of_copied,
    clippy::duration_suboptimal_units,
    clippy::format_collect,
    clippy::large_futures,
    clippy::panic,
    clippy::similar_names,
    clippy::unused_async_trait_impl,
    reason = "a test may stop at a broken answer and reads more easily so"
)]

mod database;
mod desk;
mod fixtures;
mod history;
mod linking;
mod links;
mod papers;
mod receipts;
mod rights;
mod sharing;
mod suite;
mod verify_limit;
mod view;
mod world;

use kit_db::{check_queries, unused_files};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = world::World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, accounts::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", accounts::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'accounts'"),
        "1"
    );
}
