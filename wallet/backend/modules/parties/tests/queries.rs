// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query fits the migrated database, and every filter has an index.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_db::{check_queries, unused_files};
use kit_testdb::TestDb;

#[tokio::test]
async fn every_query_of_the_module_fits_the_database() {
    let db = TestDb::new(parties::MIGRATIONS).await;
    let mut context = db.context("people", "check");
    let found = check_queries(&mut context, parties::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", parties::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
