// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other side of the calls to `ledger`, `wallets`, `pricing-limits` and `settlement`
//! (`ARC-105`). They run
//! in the program of the engine, whose own interface is that of `movement`. Each of them serves
//! at an address of its own, checks every call itself and keeps its own records, as the two
//! modules of `people` do.

mod clearing;
mod holdings;
mod pack;
mod pockets;
mod prices;
mod schedule;
mod sweeps;
mod ties;

use std::sync::Arc;

use kit_contract::shared::closure;
use kit_contract::{Beside, Module};
use kit_db::Database;
use kit_ids::Random;
use kit_program::config::{ConfigFault, Settings};
use kit_program::ground::PerCall;
use kit_program::part::{Common, Offer};
use kit_program::run::StartFault;
use kit_request::Part;
use ledger::Ledger;
use pricing_limits::PricingModule;
use settlement::SettlementModule;
use ties::Tied;
use wallets::{NativeWallets, Wallets};

pub use clearing::Clearing;
pub use holdings::Holdings;
pub use pack::{PACK_KEYS, Packs};
pub use pockets::pockets;
pub use prices::{HomeRules, Levels, Prices};
pub use ties::TIE_KEYS;

/// Where each module serves and tells its health. All of them are needed: a module without an
/// address would be missing without a word.
pub const KEYS: [&str; 8] = [
    "ledger.listen",
    "ledger.health",
    "wallets.listen",
    "wallets.health",
    "pricing.listen",
    "pricing.health",
    "settlement.listen",
    "settlement.health",
];

/// The modules as the program has composed them; the engine works with the same ones.
pub struct Made {
    /// The ledger.
    pub ledger: Ledger,
    /// The wallets over it.
    pub wallets: Wallets,
    /// Fees, rates and limits.
    pub pricing: PricingModule,
    /// Batches, positions and payout accounts.
    pub settlement: SettlementModule<Clearing>,
}

/// The four servers before they serve.
pub struct Books {
    ledger: Common,
    wallets: Common,
    pricing: Common,
    settlement: Common,
    tied: Tied,
}

fn common(
    settings: &Settings,
    user: &str,
    module: Module,
    [listen, health]: [&'static str; 2],
) -> Result<Common, ConfigFault> {
    let part = Part::home(module).ok_or(ConfigFault::Invalid("server", "the part of a module"))?;
    let mut common = Common::read(settings, part, user)?;
    common.listen = settings.address(listen)?;
    common.health = settings.local_address(health)?;
    Ok(common)
}

impl Books {
    /// Reads [`KEYS`] and [`TIE_KEYS`] beside the settings of every program; `user` is the sign-in of the program
    /// at the database.
    ///
    /// # Errors
    /// The first setting that is missing or refused.
    pub fn read(settings: &Settings, user: &str) -> Result<Self, ConfigFault> {
        let of = |module, keys| common(settings, user, module, keys);
        Ok(Self {
            ledger: of(Module::Ledger, ["ledger.listen", "ledger.health"])?,
            wallets: of(Module::Wallets, ["wallets.listen", "wallets.health"])?,
            pricing: of(Module::PricingLimits, ["pricing.listen", "pricing.health"])?,
            settlement: of(
                Module::Settlement,
                ["settlement.listen", "settlement.health"],
            )?,
            tied: Tied::read(settings)?,
        })
    }

    /// The ports on which it listens, for the rules of the program.
    pub fn ports(&self) -> impl Iterator<Item = u16> {
        let all = [&self.ledger, &self.wallets, &self.pricing, &self.settlement];
        all.into_iter()
            .flat_map(|common| [common.listen.port(), common.health.port()])
    }

    /// The ports to which it connects beside those of every program.
    pub fn asked(&self) -> impl Iterator<Item = u16> {
        self.tied.ports()
    }

    /// Serves the four modules until the signal to stop. It ends with the first that cannot.
    ///
    /// # Errors
    /// What keeps a module from serving.
    pub async fn serve(
        mut self,
        made: Made,
        database: Database,
        random: Arc<dyn Random>,
    ) -> Result<(), StartFault> {
        let Made {
            ledger,
            wallets,
            pricing,
            settlement,
        } = made;
        // All four sign in as the program, so one check holds for all.
        let queries = [
            ledger::QUERIES,
            wallets::QUERIES,
            pricing_limits::QUERIES,
            settlement::QUERIES,
        ]
        .concat();
        self.ledger
            .check(ledger::Storage, &database, random.as_ref(), &queries)
            .await?;
        // What happens to wallets, limits and batches is told while they are served. The ledger
        // has no receiver.
        let alerts = |common: &Common, module| common.alerts(module, &random);
        let told_wallets = alerts(&self.wallets, Module::Wallets)?;
        self.wallets
            .delivers::<wallets::WalletEvent>(&database, &told_wallets)?;
        let told = alerts(&self.pricing, Module::PricingLimits)?;
        self.pricing
            .delivers::<pricing_limits::PricingEvent>(&database, &told)?;
        let told = alerts(&self.settlement, Module::Settlement)?;
        self.settlement
            .delivers::<settlement::SettlementEvent>(&database, &told)?;
        let wallets = wallets.with_uses(self.tied.open(&self.wallets)?);
        let jobs = self
            .wallets
            .jobs(Module::Wallets, &database, &told_wallets, &random);
        let sweeping = sweeps::of(jobs, &Arc::new(wallets.clone()))?;
        let (books, pockets) = (Arc::new(ledger), Arc::new(NativeWallets::new(wallets)));
        let (pricing, batches) = (Arc::new(pricing), Arc::new(settlement));
        let ledger = Offer {
            database: database.clone(),
            module: ledger::Storage,
            service: "wallet.v1.LedgerService",
            operations: ledger::OPERATIONS,
            door: move |host| ledger::DbDoor(books.clone(), host),
        };
        let wallets = Offer {
            database: database.clone(),
            module: wallets::Storage,
            service: "wallet.v1.WalletService",
            operations: wallets::OPERATIONS,
            door: move |host: PerCall<wallets::Storage>| {
                let leaving = closure::DbDoor(pockets.clone(), host.clone());
                Beside(wallets::DbDoor(pockets.clone(), host), leaving)
            },
        };
        let ending = &[closure::OPERATIONS];
        let prices = Offer {
            database: database.clone(),
            module: pricing_limits::Storage,
            service: "wallet.v1.PricingService",
            operations: pricing_limits::OPERATIONS,
            door: move |host| pricing_limits::DbDoor(pricing.clone(), host),
        };
        let clearing = Offer {
            database,
            module: settlement::Storage,
            service: "wallet.v1.SettlementService",
            operations: settlement::OPERATIONS,
            door: move |host| settlement::DbDoor(batches.clone(), host),
        };
        let idle = std::future::pending;
        tokio::try_join!(
            Box::pin(self.ledger.serve(ledger, random.clone(), idle())),
            Box::pin(
                self.wallets
                    .serve_sharing(wallets, ending, random.clone(), sweeping)
            ),
            Box::pin(self.pricing.serve(prices, random.clone(), idle())),
            Box::pin(self.settlement.serve(clearing, random, idle())),
        )?;
        Ok(())
    }
}
