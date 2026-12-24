// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

mod world;

use kit_contract::testing::admitted;
use kit_contract::{Declared, Refusal};
use kit_db::{check_queries, unused_files};
use kit_errors::GeneralError;
use support::{CASES, SupportApi, SupportModule, op};
use world::World;

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, support::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", support::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'support'"),
        "1"
    );
}

#[tokio::test]
async fn an_unbuilt_operation_is_refused() {
    let world = World::new().await;
    let caller = op::SearchHelp::OPERATION.access.first().unwrap().caller;
    let admitted = admitted::<op::SearchHelp>(caller).unwrap();
    let request =
        kit_contract::suite::request::<op::SearchHelp>(CASES, "SearchHelp answers").unwrap();
    let mut context = world.context();
    let refused = SupportModule
        .search_help(&mut context, &admitted, request)
        .await
        .unwrap_err();
    let wanted = Refusal::<support::SupportError>::from(GeneralError::FeatureDisabled);
    assert_eq!(format!("{refused:?}"), format!("{:?}", wanted));
}
