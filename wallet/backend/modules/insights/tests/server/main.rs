// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::needless_pass_by_value,
    reason = "a test may stop at a broken answer, and reads answers and counts plainly"
)]

mod attack;
mod bounds;
mod budgets;
mod categories;
mod consent;
mod forecast;
mod interface;
mod life;
mod load;
mod numbers;
mod operation;
mod others;
mod privacy;
mod score;
mod stops;
mod texts;
mod views;
mod world;
mod year;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, insights::QUERIES)
        .await
        .unwrap();
    let found: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", insights::QUERIES).unwrap();
    assert_eq!(left, Vec::<String>::new());
    let findings = kit_events::check_subscriptions::<insights::InsightEvent>();
    assert_eq!(findings.len(), 0, "{findings:?}");
}
