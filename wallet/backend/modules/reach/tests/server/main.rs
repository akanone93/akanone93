// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    reason = "a test may stop at a broken answer"
)]

mod access;
mod breaks;
mod calendars;
mod contracts;
mod gateway;
mod languages;
mod line;
mod measures;
mod menus;
mod pages;
mod platform;
mod preferences;
mod privacy;
mod road;
mod scripts;
mod state;
mod suite;
mod texts;
mod tree;
mod window;
mod words;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let queries = reach::QUERIES.concat();
    let found = check_queries(&mut context, &queries).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", &queries).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'reach'"),
        "1"
    );
}
