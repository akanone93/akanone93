// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The modules `trust`, `support`, `reach` and `insights`. No other part is reachable yet: trust and
//! support are not joined, and reach is told neither a setting nor a product, so every
//! operation that needs an answer is refused.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_contract::{Code, Module};
use kit_db::{Database, Tx};
use kit_ids::{PartyId, Random, SystemClock};
use kit_jobs::Step;
use kit_money::{Currency, Money};
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use reach::window::{Asked, Portfolio};
use reach::{Configuration, GapSettings, LanguageEntry, UssdSettings, WindowSettings};

/// How many persons one page of a job holds.
const PAGE: u32 = 100;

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
    mut common: Common,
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
    let alerts = common.alerts(Module::Trust, &random)?;
    common.delivers::<trust::TrustEvent>(&database, &alerts)?;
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
    mut common: Common,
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
    let alerts = common.alerts(Module::Support, &random)?;
    common.delivers::<support::SupportEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Support, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        sweep => |ctx| {
            // The compiler cannot see that this work may change its thread, so it keeps one.
            let handle = tokio::runtime::Handle::current();
            let work = move || done(handle.block_on(module.sweep(&mut ctx)));
            tokio::task::spawn_blocking(work).await.ok()?
        };
    );
    let offer = Offer {
        database,
        module: support::Storage,
        service: "wallet.v1.SupportService",
        operations: support::OPERATIONS,
        door: move |host| support::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

pub(crate) async fn reach(
    mut common: Common,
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
    let alerts = common.alerts(Module::Reach, &random)?;
    common.delivers::<reach::ReachEvent>(&database, &alerts)?;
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
    mut common: Common,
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
    let alerts = common.alerts(Module::Insights, &random)?;
    common.delivers::<insights::InsightEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Insights, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        sync_due => |ctx| {
            let mut after = None;
            loop {
                let passed = module.sync_due(&mut ctx, after.as_deref(), PAGE).await.ok()?;
                after = passed.next;
                if after.is_none() {
                    break Some(Step::Idle);
                }
            }
        };
        sweep => |ctx| {
            let mut after = None;
            loop {
                let swept = module.sweep(&mut ctx, after.as_deref(), PAGE).await.ok()?;
                after = swept.next;
                if after.is_none() {
                    break Some(Step::Idle);
                }
            }
        };
    );
    let offer = Offer {
        database,
        module: insights::Storage,
        service: "wallet.v1.InsightService",
        operations: insights::OPERATIONS,
        door: move |host| insights::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
