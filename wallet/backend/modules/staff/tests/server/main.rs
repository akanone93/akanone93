// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    reason = "a test may stop at a broken answer and stands in for the request layer"
)]

mod access;
mod ceremony;
mod documents;
mod flow;
mod interface;
mod persons;
mod relatives;
mod rights;
mod sessions;
mod tables;
mod world;

use kit_contract::Refusal;
use kit_db::{check_queries, unused_files};
use kit_errors::GeneralError;
use staff::{CASES, op};
use world::{World, change};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, staff::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", staff::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'staff'"),
        "1"
    );
}

#[tokio::test]
async fn an_unbuilt_operation_is_refused() {
    let world = World::new().await;
    let person = world.person("a");
    let admitted = world.by::<op::StartDisplay>(person.id, None);
    let request =
        kit_contract::suite::request::<op::StartDisplay>(CASES, "StartDisplay answers").unwrap();
    let refused = world::why(change!(world, start_display, admitted, request));
    let wanted = Refusal::<staff::StaffError>::from(GeneralError::FeatureDisabled);
    assert!(refused.contains(&format!("{wanted:?}")), "{refused}");
}
