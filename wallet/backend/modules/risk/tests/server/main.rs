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

mod cases;
mod decisions;
mod faults;
mod follow_ups;
mod fraud_register;
mod interface;
mod kept;
mod lists;
mod monitoring;
mod nightly;
mod opening;
mod rating;
mod releases;
mod requests;
mod screening;
mod signals;
mod staff;
mod stage;
mod upkeep;
mod work;
mod world;

use kit_db::{check_queries, unused_files};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = world::World::new(&[]).await;
    let mut context = world.context();
    let found = check_queries(&mut context, risk::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", risk::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
