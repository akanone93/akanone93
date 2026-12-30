// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unused_async_trait_impl,
    clippy::format_collect,
    clippy::manual_assert,
    clippy::panic,
    clippy::single_match_else,
    reason = "a test may stop at a broken answer"
)]

mod closing;
mod deposits;
mod door;
mod goals;
mod group_flows;
mod groups;
mod insurance;
mod insurer_fake;
mod insurer_stops;
mod interest;
mod interface;
mod outside;
mod posting;
mod repairs;
mod rules;
mod stage;
mod stage_groups;
mod stage_insurance;
mod ussd;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, savings::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", savings::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'savings'"),
        "1"
    );
}
