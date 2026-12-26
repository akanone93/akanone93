// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ledger, wallets, pricing-limits and movement in one program: one movement, its journal and
//! its limits are one transaction of one database (architecture.md §4).

use std::sync::Arc;

use kit_db::Database;
use kit_ids::{BusinessZone, CellId, Clock, ClosingTime, Random};
use kit_money::Currency;
use ledger::{ChainKey, Chart, Ledger};
use movement::{Ends, Engine, MandateGuard, Parts, PinCheck, Screening};
use pricing_limits::{Code, PricingLimits};
use wallets::{CellLevel, NativeProvider, Wallets};

use crate::directory::OfWallets;
use crate::people::People;
use crate::standing::Silent;

/// What the engine gets from outside its own modules.
pub struct Outside {
    /// The rules of the newest snapshot.
    pub configuration: Arc<dyn movement::Configuration>,
    /// Screening.
    pub screening: Arc<dyn Screening>,
    /// Who knows the owners of the wallets.
    pub people: Arc<People>,
    /// What has ended.
    pub ends: Arc<dyn Ends>,
    /// The check of a sealed PIN.
    pub pins: Arc<dyn PinCheck>,
    /// The guard of mandates.
    pub guard: Arc<dyn MandateGuard>,
    /// The stops on wallets.
    pub stops: Arc<dyn wallets::Stops>,
    /// The key that seals the chain of the journals.
    pub chain_key: Arc<dyn ChainKey>,
}

/// The facts of the institution that do not change while the program runs.
#[derive(Clone)]
pub struct Core {
    /// The cell.
    pub cell: CellId,
    /// The home country.
    pub country: Code,
    /// The currency.
    pub currency: Currency,
    /// The zone of the business day.
    pub zone: BusinessZone,
    /// The closing time of the business day.
    pub closing: ClosingTime,
}

/// The engine with the ledger and the wallets under it.
#[must_use]
pub fn compose(
    core: Core,
    database: Database,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
    outside: Outside,
) -> (Engine, Ledger) {
    let settings = ledger::Settings::new(Chart::standard(), core.zone.clone(), core.closing);
    let ledger = Ledger::new(
        clock.clone(),
        random.clone(),
        Arc::new(Arc::new(settings)),
        Arc::new(Silent),
    )
    .with_chain_key(outside.chain_key);
    let wallets = Wallets::new(
        ledger.clone(),
        clock.clone(),
        random.clone(),
        Arc::new(wallets::Settings::new(vec![core.currency])),
        Arc::new(Silent),
        outside.stops,
    )
    .with_levels(Arc::new(CellLevel::Normal));
    let directory = OfWallets {
        wallets: wallets.clone(),
        people: outside.people,
        country: core.country,
    };
    let engine = Engine::new(Parts {
        provider: NativeProvider::new(wallets.clone(), database),
        wallets,
        cell: core.cell,
        zone: core.zone,
        closing: core.closing,
        pricing: PricingLimits::new(clock.clone()),
        configuration: outside.configuration,
        directory: Arc::new(directory),
        screening: outside.screening,
        pins: outside.pins,
        guard: outside.guard,
        ends: outside.ends,
        clock,
        random,
    });
    (engine, ledger)
}
