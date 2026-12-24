// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query fits the database.

use std::path::Path;

use kit_db::{check_queries, unused_files};
use pricing_limits::QUERIES;

use crate::harness::migrated;

// Verifies: PRL-032.
#[tokio::test]
async fn every_query_fits_the_database_and_every_file_is_used() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    assert_eq!(check_queries(&mut context, QUERIES).await, Ok(Vec::new()));
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        unused_files(folder, "queries", QUERIES).unwrap(),
        Vec::<String>::new()
    );
}
