// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Alpha and Beta with `transfers` over the real modules.

use std::sync::{Arc, Mutex};

use kit_contract::{Admitted, Declared, Wire};
use kit_testdb::TestDb;
use movement::{Engine, MovementQuote};
use serde_json::Value;
use transfer_story::{Host, Real, RealParts};
use transfers::TransferModule;
use wallets::NativeWallets;

use crate::customer::Customer;
use crate::foreign::Foreign;
use crate::world::{World, deadline};

pub(crate) struct Held(pub(crate) Arc<World>);

impl Host for Held {
    fn engine(&self) -> &Engine {
        &self.0.engine
    }
}

pub(crate) type Module = TransferModule<Real<Held, Foreign>>;

pub(crate) fn read<R: Wire>(value: &Value) -> R {
    R::read(value.clone()).unwrap()
}

pub(crate) struct Stage {
    pub(crate) world: Arc<World>,
    pub(crate) alpha: Customer,
    pub(crate) beta: Customer,
    pub(crate) own: TestDb,
    pub(crate) module: Module,
    /// The newest quote of `movement`: what the app shows and signs.
    quoted: Arc<Mutex<Option<MovementQuote>>>,
}

impl Stage {
    pub(crate) async fn new() -> Self {
        let world = World::new(1_000_000).await;
        let alpha = Customer::join(&world, "Alpha", "482916").await;
        let beta = Customer::join(&world, "Beta", "739154").await;
        let world = Arc::new(world);
        let quoted = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&quoted);
        let real = Arc::new(Real::new(RealParts {
            host: Held(Arc::clone(&world)),
            parties: world.parties.clone(),
            people: world.people_db.clone(),
            wallets: NativeWallets::new(world.wallets.clone()),
            engine: world.engine_db.clone(),
            receivers: Arc::clone(&world.receivers),
            cell: world.cell,
            deadline: Arc::new(deadline),
            quoted: Arc::new(move |quote: &MovementQuote| {
                *kept.lock().unwrap() = Some(quote.clone());
            }),
            foreign: Arc::new(Foreign),
        }));
        let own = TestDb::new(transfers::MIGRATIONS).await;
        let module = TransferModule::new(
            Arc::new(kit_ids::SystemClock),
            Arc::new(kit_ids::SystemRandom),
            real,
            b"a test key",
        );
        Self {
            world,
            alpha,
            beta,
            own,
            module,
            quoted,
        }
    }

    pub(crate) fn asked<O: Declared>(&self, who: &Customer) -> Admitted<O> {
        who.admitted::<O>(&self.world, None, self.world.key())
    }

    pub(crate) fn last_quote(&self) -> MovementQuote {
        self.quoted.lock().unwrap().clone().expect("no quote")
    }
}
