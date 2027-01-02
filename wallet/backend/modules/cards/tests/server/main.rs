// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

mod authorise;
mod cash;
mod clearing;
mod controls;
mod disputes;
mod fakes;
mod foreign;
mod holds;
mod life;
mod online;
mod request;
mod states;
mod suite;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::empty().await;
    let mut context = world.context();
    let found = check_queries(&mut context, cards::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", cards::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
