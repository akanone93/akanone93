// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]
#![allow(clippy::panic, reason = "a test may stop at a broken answer")]
#![allow(
    clippy::indexing_slicing,
    reason = "a test reads samples that it knows"
)]

mod acceptance;
mod applications;
mod cancelling;
mod covering;
mod day_end;
mod decisions;
mod fakes;
mod flows;
mod guarantor;
mod hardship;
mod lender;
mod payout;
mod products;
mod repayment;
mod reporting;
mod staff_stops;
mod stops;
mod suite;
mod world;
mod writeoff;

use kit_db::{check_queries, unused_files};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::staged("").await;
    let mut context = world.context();
    let found = check_queries(&mut context, lending::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", lending::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'lending'"),
        "1"
    );
}
