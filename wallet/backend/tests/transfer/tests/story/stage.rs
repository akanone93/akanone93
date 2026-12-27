// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Alpha and Beta with `transfers` over the real modules.

use std::sync::{Arc, Mutex};

use kit_contract::{Admitted, Confirmation, Declared, Wire};
use kit_ids::MandateId;
use kit_testdb::TestDb;
use movement::{Engine, Movement, MovementQuote, MovementState};
use serde_json::{Value, json};
use transfer_story::{Host, Real, RealParts};
use transfers::{TransferApi, TransferModule, op};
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

pub(crate) fn money(units: i64) -> Value {
    json!({"currencyCode": "ETB", "minorUnits": units.to_string()})
}

pub(crate) struct Stage {
    pub(crate) world: Arc<World>,
    pub(crate) alpha: Customer,
    pub(crate) beta: Customer,
    pub(crate) own: TestDb,
    pub(crate) module: Module,
    pub(crate) foreign: Arc<Foreign>,
    /// What the app confirmed for the next mandate.
    pub(crate) mandate: Arc<Mutex<Option<(MandateId, Confirmation)>>>,
    /// The newest quote of `movement`: what the app shows and signs.
    quoted: Arc<Mutex<Option<MovementQuote>>>,
}

impl Stage {
    pub(crate) async fn new() -> Self {
        let world = World::new(1_000_000).await;
        let alpha = Customer::join(&world, "Alpha", "482916").await;
        let beta = Customer::join(&world, "Beta", "739154").await;
        let world = Arc::new(world);
        let names = [(&alpha, "Alpha"), (&beta, "Beta")];
        let names = names.map(|(who, name)| (who.party.to_string(), name));
        let quoted = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&quoted);
        let foreign = Arc::new(Foreign::default());
        let mandate: Arc<Mutex<Option<(MandateId, Confirmation)>>> = Arc::default();
        let confirmed = Arc::clone(&mandate);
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
            compared: Arc::new(move |party: &str, name: &str| {
                let registered = names.iter().any(|(id, own)| id == party && *own == name);
                if registered {
                    transfers::Checked::Match(None)
                } else {
                    transfers::Checked::NoMatch(None)
                }
            }),
            foreign: Arc::clone(&foreign),
            mandated: Arc::new(move || confirmed.lock().unwrap().clone()),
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
            foreign,
            mandate,
            quoted,
        }
    }

    pub(crate) fn asked<O: Declared>(&self, who: &Customer) -> Admitted<O> {
        who.admitted::<O>(&self.world, None, self.world.key())
    }

    /// Money for Alpha, then one payment to Beta, confirmed and booked.
    pub(crate) async fn paid(&self, units: i64) -> Movement {
        self.alpha.fund(&self.world, 10_000).await;
        let mut ctx = self.own.context("transfers", "stf_1");
        let named = json!({"receiver": {"phone": self.beta.number}, "name": "Beta"});
        let asked = self.asked::<op::CheckPayee>(&self.alpha);
        let checked = self
            .module
            .check_payee(&mut ctx, &asked, read(&named))
            .await;
        let checked = checked.map(|c| c.write()).map_err(|e| format!("{e:?}"));
        let checked = checked.expect("CheckPayee");
        let request = read(&json!({
            "source": {"walletId": self.alpha.wallet.to_string()},
            "receiver": {"phone": self.beta.number},
            "amount": money(units),
            "name": "Beta",
            "acceptedCheckId": checked["check"]["checkId"],
        }));
        let asked = self.asked::<op::Prepare>(&self.alpha);
        let prepared = self.module.prepare(&mut ctx, &asked, request).await;
        let prepared = prepared.map(|p| p.write()).map_err(|e| format!("{e:?}"));
        prepared.expect("Prepare");
        self.confirmed(&self.alpha, "482916").await
    }

    /// The person confirms the newest quote with PIN and phone key, and the money moves.
    pub(crate) async fn confirmed(&self, who: &Customer, pin: &str) -> Movement {
        let quote = self.last_quote();
        let ready = who.approve(&self.world, &quote, pin).await.unwrap();
        let moved = who.submit(&self.world, &ready).await.unwrap();
        assert_eq!(moved.state, MovementState::Completed);
        self.carry().await;
        moved
    }

    /// The money of both, and that the ledger still sums to nothing.
    pub(crate) async fn holds(&self, alpha: i64, beta: i64) {
        assert_eq!(self.alpha.available(&self.world).await, alpha);
        assert_eq!(self.beta.available(&self.world).await, beta);
        let uneven = self.world.db.ask(
            "SELECT count(*) FROM (SELECT journal_id FROM ledger.line GROUP BY journal_id, \
             currency HAVING sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) <> 0) AS u",
        );
        assert_eq!(uneven, "0");
    }

    pub(crate) fn last_quote(&self) -> MovementQuote {
        self.quoted.lock().unwrap().clone().expect("no quote")
    }
}
