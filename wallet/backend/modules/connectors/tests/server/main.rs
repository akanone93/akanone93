// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a real database, with simulators as external systems.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::as_conversions,
    reason = "a test may stop at a broken answer"
)]

/// One changing operation in a transaction of its own, as the request layer runs it.
macro_rules! change {
    ($world:expr, $op:ty, $method:ident, $caller:expr, $request:expr) => {{
        use connectors::ConnectorApi as _;
        let caller: kit_contract::Admitted<$op> = $caller;
        let request = $request;
        let mut ctx = $world.context();
        let done = ctx.transaction_boxed(kit_db::Cause::operation("connector.Test"), |tx| {
            let (caller, module, request) = (&caller, &$world.module, request.clone());
            Box::pin(
                async move { Ok::<_, kit_db::DbError>(module.$method(tx, caller, request).await) },
            )
        });
        done.await.unwrap()
    }};
}

mod callbacks;
mod calls;
mod credentials;
mod files;
mod foreign;
mod interface;
mod interface_stage;
mod leftovers;
mod live;
mod money;
mod outcomes;
mod protection;
mod registry;
mod reports;
mod several;
mod signed;
mod signer;
mod sim;
mod suite;
mod targets;
mod world;

use kit_db::{check_queries, unused_files};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = world::World::new().await;
    let mut context = world.context();
    let found = check_queries(&mut context, connectors::QUERIES)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", connectors::QUERIES).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
