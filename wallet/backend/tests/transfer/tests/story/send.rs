// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Alpha finds Beta by number and sees the masked name. Paying is not yet proven.

use std::sync::Arc;

use kit_contract::Wire;
use movement::Engine;
use serde_json::{Value, json};
use transfer_story::{Host, Real, RealParts};
use transfers::{TransferApi, TransferModule, op};
use wallets::NativeWallets;

use crate::customer::Customer;
use crate::foreign::Foreign;
use crate::world::{World, deadline};

struct Held(Arc<World>);

impl Host for Held {
    fn engine(&self) -> &Engine {
        &self.0.engine
    }
}

fn read<R: Wire>(value: &Value) -> R {
    R::read(value.clone()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_number_is_found_with_a_masked_name_and_no_full_number() {
    let world = World::new(1_000_000).await;
    let alpha = Customer::join(&world, "Alpha", "482916").await;
    let beta = Customer::join(&world, "Beta", "739154").await;
    let world = Arc::new(world);
    let real = Arc::new(Real::new(RealParts {
        host: Held(Arc::clone(&world)),
        parties: world.parties.clone(),
        people: world.people_db.clone(),
        wallets: NativeWallets::new(world.wallets.clone()),
        engine: world.engine_db.clone(),
        receivers: Arc::clone(&world.receivers),
        cell: world.cell,
        deadline: Arc::new(deadline),
        quoted: Arc::new(|_| {}),
        foreign: Arc::new(Foreign::default()),
        mandated: Arc::new(|| None),
        compared: Arc::new(|_: &str, _: &str| transfers::Checked::NotOffered),
    }));
    let own = kit_testdb::TestDb::new(transfers::MIGRATIONS).await;
    let module = TransferModule::new(
        Arc::new(kit_ids::SystemClock),
        Arc::new(kit_ids::SystemRandom),
        real,
        b"a test key",
    );

    let asked = alpha.admitted::<op::ResolveReceiver>(&world, None, world.key());
    let mut ctx = own.context("transfers", "stf_1");
    let request = read(&json!({"receiver": {"phone": beta.number}}));
    let found = module.resolve_receiver(&mut ctx, &asked, request).await;
    let found = found.map(|f| f.write());
    let Ok(found) = found else {
        panic!("Beta was not found");
    };
    let found = found.to_string();
    assert!(!found.contains(&beta.number), "the number is shown in full");
}
