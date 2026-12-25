// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query fits the migrated database, and no file of a query is left over.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use kit_db::{check_queries, unused_files};
use kit_testdb::TestDb;

#[tokio::test]
async fn every_query_fits_the_database() {
    let db = TestDb::new(identity::MIGRATIONS).await;
    let mut context = db.context("identity", "stf_1");
    let found = check_queries(&mut context, identity::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", identity::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
