// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "a test may stop at a broken answer"
)]
#![allow(
    clippy::unused_async_trait_impl,
    reason = "the modules that the tests play await nothing"
)]

mod assisted;
mod closing;
mod interface;
mod interface_rows;
mod interface_sql;
mod journeys;
mod linking;
mod periodic;
mod related;
mod review;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, onboarding::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", onboarding::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
