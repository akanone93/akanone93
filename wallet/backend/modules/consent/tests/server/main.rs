// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

mod deletion;
mod giving;
mod later;
mod privacy;
mod retention;
mod world;

use consent::{ConsentApi, op};
use kit_contract::Caller;
use kit_db::{check_queries, unused_files};
use world::{World, code, request};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, consent::QUERIES).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if folder.join("queries").is_dir() {
        let left = unused_files(folder, "queries", consent::QUERIES).unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM kit.modules WHERE name = 'consent'"),
        "1"
    );
}

#[tokio::test]
async fn an_unbuilt_operation_is_refused() {
    let world = World::new().await;
    let admitted = world.as_::<op::GetRegister>(Caller::Staff);
    let request = request::<op::GetRegister>(serde_json::json!({}));
    let mut context = world.context();
    let refused = world
        .module
        .get_register(&mut context, &admitted, request)
        .await;
    assert!(code(&refused).contains("WLT-0013"), "{}", code(&refused));
}
