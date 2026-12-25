// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    reason = "a test may stop at a broken answer and stands in for the request layer"
)]

mod abuse;
mod asked;
mod calls;
mod confirm;
mod database;
mod helper;
mod interface;
mod interface_closing;
mod lift;
mod notice;
mod overview;
mod people;
mod protect;
mod report;
mod report_attacks;
mod report_keep;
mod rows;
mod stop;
mod stops;
mod stops_flows;
mod stops_reports;
mod stub;
mod trusted;
mod warning;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let queries = trust::QUERIES.concat();
    let found = check_queries(&mut context, &queries).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", &queries).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world.ask("SELECT count(*) FROM kit.modules WHERE name = 'trust'"),
        "1"
    );
}
