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

mod access;
mod apps;
mod coupons;
mod crash;
mod database;
mod ending;
mod histories;
mod hostile;
mod interface;
mod keys;
mod listing;
mod mandates;
mod offers;
mod open_ends;
mod others;
mod partners;
mod payments;
mod places;
mod points;
mod referrals;
mod seeds;
mod stops;
mod targets;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::empty().await;
    let mut context = world.context();
    let found = check_queries(&mut context, marketplace::QUERIES)
        .await
        .unwrap();
    assert!(
        found.is_empty(),
        "{}",
        found
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", marketplace::QUERIES).unwrap();
    assert_eq!(left, Vec::<String>::new());
    let findings = kit_events::check_subscriptions::<marketplace::MarketEvent>();
    assert_eq!(findings.len(), 0, "{findings:?}");
    assert_eq!(
        world.one("SELECT count(*) FROM kit.modules WHERE name = 'market'"),
        "1"
    );
}
