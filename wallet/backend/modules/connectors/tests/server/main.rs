// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database, with simulators as external systems.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::as_conversions,
    reason = "a test may stop at a broken answer"
)]

mod calls;
mod money;
mod outcomes;
mod protection;
mod registry;
mod signer;
mod sim;
mod world;

use kit_db::{check_queries, unused_files};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = world::World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, connectors::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", connectors::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
