// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queries against the migrated database.

use kit_db::{check_queries, unused_files};

use crate::world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, merchants::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", merchants::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
}
