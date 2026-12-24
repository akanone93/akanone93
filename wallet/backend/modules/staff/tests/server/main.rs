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

mod persons;
mod sessions;
mod tables;
mod world;

use kit_contract::Refusal;
use kit_db::{check_queries, unused_files};
use kit_errors::GeneralError;
use staff::{CASES, StaffApi, op};
use world::World;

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
    let admitted = world.by::<op::ListRoles>(person.id, None);
    let request =
        kit_contract::suite::request::<op::ListRoles>(CASES, "ListRoles answers").unwrap();
    let refused = world
        .module
        .list_roles(&mut world.context(), &admitted, request)
        .await
        .unwrap_err();
    let wanted = Refusal::<staff::StaffError>::from(GeneralError::FeatureDisabled);
    assert_eq!(format!("{refused:?}"), format!("{wanted:?}"));
}
