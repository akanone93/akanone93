// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test may stop at a broken answer"
)]

mod asking;
mod attacks;
mod billing;
mod billing_world;
mod catalog;
mod cleaning;
mod closing;
mod company;
mod crash;
mod database;
mod debits;
mod debits_world;
mod engine;
mod files;
mod files_formats;
mod files_more;
mod files_salaries;
mod files_vault;
mod flows;
mod hostile;
mod interface;
mod later_orders;
mod load;
mod mandates;
mod orders;
mod others;
mod payments;
mod record;
mod refusals;
mod rules;
mod software;
mod statements;
mod suppliers;
mod users;
mod ussd;
mod world;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::empty().await;
    let mut context = world.context();
    let found = check_queries(&mut context, business::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", business::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world.one("SELECT count(*) FROM kit.modules WHERE name = 'business'"),
        "1"
    );
    assert_eq!(
        kit_events::check_subscriptions::<business::BusinessEvent>(),
        Vec::<String>::new()
    );
}
