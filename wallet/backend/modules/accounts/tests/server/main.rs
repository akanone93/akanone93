// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

mod suite;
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
