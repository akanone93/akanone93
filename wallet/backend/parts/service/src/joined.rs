// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The modules `trust`, `support`, `reach` and `insights` with the values of the institution. No
//! other part is reachable yet, so every operation that needs an answer of one is refused.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_contract::{Code, Module};
use kit_db::{Database, Tx};
use kit_ids::{Clock as _, PartyId, Random, SystemClock};
use kit_jobs::Step;
use kit_money::Money;
use kit_program::config::ConfigFault;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use reach::window::{Asked, Portfolio};
use reach::{Configuration, GapSettings, LanguageEntry, UssdSettings, WindowSettings};
use standing::{Chosen, House};

use crate::around::Around;
use crate::supporting::{Settled, settings};

/// How many persons one page of a job holds.
const PAGE: u32 = 100;

/// What `reach` is told. The languages and the products of the window come with documents whose
/// form this program does not know, so there is no answer for them.
struct Reached {
    ussd: UssdSettings,
    gap: GapSettings,
}

impl Configuration for Reached {
    fn ussd(&self) -> Option<UssdSettings> {
        Some(self.ussd)
    }
    fn languages(&self) -> Option<Vec<LanguageEntry>> {
        None
    }
    fn window(&self) -> Option<WindowSettings> {
        None
    }
    fn gap(&self) -> Option<GapSettings> {
        Some(self.gap)
    }
}

fn reached(chosen: &Chosen) -> Result<Reached, StartFault> {
    let threshold = chosen.count("reach.gapThreshold")?;
    let threshold = u8::try_from(threshold)
        .map_err(|_| ConfigFault::Invalid("reach.gapThreshold", "points"))?;
    Ok(Reached {
        ussd: UssdSettings {
            // Without a word of the country the channel stays closed and a person is asked.
            channel_allowed: chosen.law_flag("ussd.channelAllowed").unwrap_or(false),
            enabled: chosen.word("reach.ussdEnabled")? == "on",
            opt_in_required: chosen.law_flag("ussd.optInRequired").unwrap_or(true),
            session_limit_seconds: chosen.seconds("reach.ussdSessionLimit")?,
        },
        gap: GapSettings {
            threshold_points: threshold,
            sample: chosen.count("reach.gapSample")?,
        },
    })
}

/// What `trust` is told. No other part is joined to it.
struct Trusted(trust::Settings);

impl trust::ReportPorts for Trusted {}

impl trust::Ports for Trusted {
    fn settings(&self) -> impl Future<Output = Option<trust::Settings>> + Send {
        core::future::ready(Some(self.0))
    }
}

fn trusted(chosen: &Chosen) -> Result<Trusted, StartFault> {
    Ok(Trusted(trust::Settings {
        undo_time: chosen.span("trust.undoTime")?,
        lift_wait: chosen.span("trust.liftWait")?,
        stop_cancel_age: chosen.span("trust.stopCancelAge")?,
        stop_code_tries: chosen.count("trust.stopCodeTries")?,
        stops_per_network: chosen.count("trust.stopsPerNetwork")?,
        trusted_answer_time: chosen.span("trust.trustedAnswerTime")?,
        hint_max_age: chosen.span("trust.hintMaxAge")?,
    }))
}

fn insight(chosen: &Chosen, house: &House) -> Result<insights::Settings, StartFault> {
    let offset = house.offset_seconds(SystemClock.now()).unwrap_or(0);
    let days = |key| Ok::<u32, StartFault>(chosen.seconds(key)?.div_euclid(86_400));
    Ok(insights::Settings {
        erase_within_seconds: chosen.seconds("insight.eraseWithin")?,
        sync_interval_seconds: chosen.seconds("insight.syncInterval")?,
        max_budgets: chosen.count("insight.maxBudgets")?,
        utc_offset_minutes: i32::try_from(offset.div_euclid(60)).unwrap_or(0),
        interval_tolerance_days: days("insight.intervalTolerance")?,
        amount_tolerance_percent: chosen.count("insight.amountTolerance")?,
        price_rise_percent: chosen.count("insight.priceRise")?,
        forecast_alert_percent: chosen.count("insight.forecastAlert")?,
        score_per_month: chosen.count("insight.scorePerMonth")?,
        ..insights::Settings::new(house.currency)
    })
}

struct Absent;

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
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    for queries in trust::QUERIES {
        common
            .check(trust::Storage, &database, random.as_ref(), queries)
            .await?;
    }
    let register = include_str!("../../../../registers/settings/trust.json");
    let (keys, random_of) = (keys.clone(), random.clone());
    let module = around.live(register, move |_, chosen, _| {
        Ok(trust::TrustModule::new(
            Arc::new(trusted(chosen)?),
            random_of.clone(),
            trust::Keys::new(&keys.mark),
            trust::Timing::default(),
        ))
    })?;
    let alerts = around.alerts;
    common.delivers::<trust::TrustEvent>(&database, &alerts)?;
    let offer = Offer {
        database,
        module: trust::Storage,
        service: "wallet.v1.TrustService",
        operations: trust::OPERATIONS,
        door: move |host| trust::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

pub(crate) async fn support(
    mut common: Common,
    database: Database,
    around: Around,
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
    let register = include_str!("../../../../registers/settings/support.json");
    let (keys, random_of, database_of) = (keys.clone(), random.clone(), database.clone());
    let module = around.live(register, move |_, chosen, house| {
        let sealed = support::Keys::new(&keys.mark, &keys.seal)
            .ok_or(StartFault::Keys("the keys of the module"))?;
        Ok(support::SupportModule::new(
            Arc::new(Settled(settings(chosen, &house)?)),
            sealed,
            Arc::new(SystemClock),
            random_of.clone(),
            database_of.clone(),
        ))
    })?;
    let alerts = around.alerts;
    common.delivers::<support::SupportEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Support, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        sweep => |ctx| {
            // The compiler cannot see that this work may change its thread, so it keeps one.
            let handle = tokio::runtime::Handle::current();
            let module = module.now();
            let work = move || done(handle.block_on(module.sweep(&mut ctx)));
            tokio::task::spawn_blocking(work).await.ok()?
        };
    );
    let offer = Offer {
        database,
        module: support::Storage,
        service: "wallet.v1.SupportService",
        operations: support::OPERATIONS,
        door: move |host| support::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

pub(crate) async fn reach(
    mut common: Common,
    database: Database,
    around: Around,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    for queries in reach::QUERIES {
        common
            .check(reach::Storage, &database, random.as_ref(), queries)
            .await?;
    }
    let register = include_str!("../../../../registers/settings/reach.json");
    let module = around.live(register, |_, chosen, _| {
        let told = Arc::new(reached(chosen)?);
        Ok(reach::ReachModule::new(told, Arc::new(Absent)))
    })?;
    let alerts = around.alerts;
    common.delivers::<reach::ReachEvent>(&database, &alerts)?;
    let offer = Offer {
        database,
        module: reach::Storage,
        service: "wallet.v1.ReachService",
        operations: reach::OPERATIONS,
        door: move |host| reach::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

pub(crate) async fn insights(
    mut common: Common,
    database: Database,
    around: Around,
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
    let register = include_str!("../../../../registers/settings/insights.json");
    let keys = keys.clone();
    let module = around.live(register, move |_, chosen, house| {
        insights::InsightModule::new(
            Arc::new(SystemClock),
            insight(chosen, &house)?,
            Arc::new(insights::Unjoined),
            &keys.mark,
        )
        .map_err(|_| StartFault::Serve("the settings of insights"))
    })?;
    let alerts = around.alerts;
    common.delivers::<insights::InsightEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Insights, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        sync_due => |ctx| {
            let mut after = None;
            loop {
                let passed = module.now().sync_due(&mut ctx, after.as_deref(), PAGE).await.ok()?;
                after = passed.next;
                if after.is_none() {
                    break Some(Step::Idle);
                }
            }
        };
        sweep => |ctx| {
            let mut after = None;
            loop {
                let swept = module.now().sweep(&mut ctx, after.as_deref(), PAGE).await.ok()?;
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
        door: move |host| insights::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
