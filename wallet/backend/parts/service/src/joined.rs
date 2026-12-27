// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The modules `trust`, `support`, `reach` and `insights`. No other part is reachable yet: trust and
//! support are not joined, and reach is told neither a setting nor a product, so every
//! operation that needs an answer is refused.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_contract::Code;
use kit_db::{Database, Tx};
use kit_ids::{PartyId, Random, SystemClock};
use kit_money::{Currency, Money};
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use reach::window::{Asked, Portfolio};
use reach::{Configuration, GapSettings, LanguageEntry, UssdSettings, WindowSettings};

struct Absent;

impl Configuration for Absent {
    fn ussd(&self) -> Option<UssdSettings> {
        None
    }
    fn languages(&self) -> Option<Vec<LanguageEntry>> {
        None
    }
    fn window(&self) -> Option<WindowSettings> {
        None
    }
    fn gap(&self) -> Option<GapSettings> {
        None
    }
}

impl Portfolio for Absent {
    fn interest_bearing<'a>(&'a self, _: &'a mut Tx<'_>, _: PartyId) -> Asked<'a, Vec<Code>> {
        Box::pin(async { Ok(None) })
    }
    fn window_products<'a>(
        &'a self,
        _: &'a mut Tx<'_>,
        _: PartyId,
        _: &'a str,
    ) -> Asked<'a, Vec<Code>> {
        Box::pin(async { Ok(None) })
    }
    fn balances<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Money>>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

pub(crate) async fn trust(
    common: Common,
    database: Database,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    for queries in trust::QUERIES {
        common
            .check(trust::Storage, &database, random.as_ref(), queries)
            .await?;
    }
    let module = Arc::new(trust::TrustModule::new(
        Arc::new(trust::Unjoined),
        random.clone(),
        trust::Keys::new(&keys.mark),
        trust::Timing::default(),
    ));
    let offer = Offer {
        database,
        module: trust::Storage,
        service: "wallet.v1.TrustService",
        operations: trust::OPERATIONS,
        door: move |host| trust::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

pub(crate) async fn support(
    common: Common,
    database: Database,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common
        .check(
            support::Storage,
            &database,
            random.as_ref(),
            support::QUERIES,
        )
        .await?;
    let sealed = support::Keys::new(&keys.mark, &keys.seal)
        .ok_or(StartFault::Keys("the keys of the module"))?;
    let module = Arc::new(support::SupportModule::new(
        Arc::new(support::Unjoined),
        sealed,
        Arc::new(SystemClock),
        random.clone(),
        database.clone(),
    ));
    let offer = Offer {
        database,
        module: support::Storage,
        service: "wallet.v1.SupportService",
        operations: support::OPERATIONS,
        door: move |host| support::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

pub(crate) async fn reach(
    common: Common,
    database: Database,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    for queries in reach::QUERIES {
        common
            .check(reach::Storage, &database, random.as_ref(), queries)
            .await?;
    }
    let absent = Arc::new(Absent);
    let module = Arc::new(reach::ReachModule::new(absent.clone(), absent));
    let offer = Offer {
        database,
        module: reach::Storage,
        service: "wallet.v1.ReachService",
        operations: reach::OPERATIONS,
        door: move |host| reach::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

pub(crate) async fn insights(
    common: Common,
    database: Database,
    currency: Currency,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common
        .check(
            insights::Storage,
            &database,
            random.as_ref(),
            insights::QUERIES,
        )
        .await?;
    let module = insights::InsightModule::new(
        Arc::new(SystemClock),
        insights::Settings::new(currency),
        Arc::new(insights::Unjoined),
        &keys.mark,
    )
    .map_err(|_| StartFault::Serve("the settings of insights"))?;
    let module = Arc::new(module);
    let offer = Offer {
        database,
        module: insights::Storage,
        service: "wallet.v1.InsightService",
        operations: insights::OPERATIONS,
        door: move |host| insights::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}
