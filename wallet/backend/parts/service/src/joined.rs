// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The modules `trust`, `support`, `reach` and `insights` with the values of the institution. No
//! other part is reachable yet, so every operation that needs an answer of one is refused.

use core::future::{Future, ready};
use core::pin::Pin;
use core::time::Duration;
use std::sync::Arc;

use kit_contract::Beside;
use kit_contract::shared::closure;
use kit_contract::{Code, EntityRef, Module};
use kit_db::{Database, Tx};
use kit_ids::{Clock as _, MovementId, PartyId, Random, SystemClock, WalletId};
use kit_jobs::Step;
use kit_money::Money;
use kit_program::ask::OnWork;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use reach::window::{Asked, Portfolio};
use reach::{Configuration, GapSettings, LanguageEntry, UssdSettings, WindowSettings};
use standing::{Chosen, House};
use trust::{
    KeepRules, NoticeLimits, PaymentFacts, ProtectionOrder, Protective, Receiver, ReportAction,
    ReportDone, ReportOrder, ReportSettings, StepDone, StepOrder, TrustStep, TrustWarningCode,
};

use crate::around::Around;
use crate::net::{Facts, Net};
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

/// What `trust` is told, and the parts that it asks.
struct Trusted {
    settings: trust::Settings,
    protective: Protective,
    notices: NoticeLimits,
    reports: ReportSettings,
    /// `trust.warningPause`, the same for every warning.
    pause: Duration,
    /// `trust.warningShare` in hundredths of a percent.
    share: u32,
    /// `trust.firstPaymentWait` of the institution, the same for every customer.
    floor: Duration,
    net: Arc<Net>,
}

impl trust::ReportPorts for Trusted {
    fn beside<F>(work: F) -> impl Future<Output = F::Output> + Send + 'static
    where
        F: Future<Output: Send> + Send + 'static,
    {
        OnWork::taken_along(work)
    }
    fn report_settings(&self) -> impl Future<Output = Option<ReportSettings>> + Send {
        ready(Some(self.reports))
    }

    async fn payment(&self, movement: MovementId) -> Option<Option<PaymentFacts>> {
        let found = self.net.facts(&movement.to_string()).await.ok()?;
        Some(found.as_ref().and_then(paid))
    }

    /// The case goes to `risk`, a lost phone to `identity` and a recall, below the pass of the
    /// person who reports, to `transfers`, and every payment to `support`. Every other step waits and is tried again; the end
    /// of other sessions needs the session of the report, which is not stored.
    async fn act(&self, order: &ReportOrder) -> Option<ReportDone> {
        match order.action {
            ReportAction::Case => {
                let case = self.net.report_case(order).await.ok()?;
                EntityRef::parse(&case).ok().map(ReportDone::Referenced)
            }
            ReportAction::PhoneBlock => {
                let blocked = self.net.block_phone(order).await;
                blocked.ok().map(|()| ReportDone::Done)
            }
            ReportAction::Recall => {
                let asked = self.net.recall(order).await.ok()?;
                Some(asked.map_or(ReportDone::Done, ReportDone::NotPossible))
            }
            ReportAction::Dispute => self.net.dispute(order).await.ok(),
            _ => None,
        }
    }
}

/// A payment as a report takes it; nothing for money that no customer has paid.
fn paid(facts: &Facts) -> Option<PaymentFacts> {
    let wallet = facts.receiver_ref.as_ref().map(ToString::to_string);
    let receiver = match (facts.receiver, wallet) {
        (Some(party), Some(wallet)) => {
            WalletId::parse(&wallet)
                .ok()
                .map(|wallet| Receiver::Inside {
                    party,
                    wallet,
                    person: facts.destination == "WALLET",
                    first: !facts.paid_before,
                })
        }
        (None, Some(account)) => Some(Receiver::Outside(account)),
        _ => None,
    };
    let completed = facts.state == "COMPLETED";
    Some(PaymentFacts {
        payer: facts.payer?,
        amount: facts.amount,
        made_at: facts.created_at,
        completed_at: facts.final_at.filter(|_| completed),
        returned: facts.returned,
        receiver,
    })
}

impl trust::Ports for Trusted {
    fn settings(&self) -> impl Future<Output = Option<trust::Settings>> + Send {
        ready(Some(self.settings))
    }
    /// Payments and sessions. `exits` waits for the watch, `waiting` for `movement`, and
    /// `cards` for somebody who names the cards of the person.
    async fn carry_out(&self, order: &StepOrder) -> Option<StepDone> {
        let done = match order.step {
            TrustStep::Payments => self.net.stop_payments(order).await,
            TrustStep::Sessions => self.net.end_sessions(order).await,
            _ => return None,
        };
        done.ok().map(|()| StepDone::Done)
    }
    async fn protect(&self, order: &ProtectionOrder) -> Option<bool> {
        self.net.protect(order).await.ok().map(|()| true)
    }
    fn protective(&self) -> impl Future<Output = Option<Protective>> + Send {
        ready(Some(self.protective))
    }
    fn first_payment_floor(&self, _: PartyId) -> impl Future<Output = Option<Duration>> + Send {
        ready(Some(self.floor))
    }
    fn notice_limits(&self) -> impl Future<Output = Option<NoticeLimits>> + Send {
        ready(Some(self.notices))
    }
    fn warning_pause(&self, _: TrustWarningCode) -> impl Future<Output = Option<Duration>> + Send {
        ready(Some(self.pause))
    }
    fn warning_share(&self) -> impl Future<Output = Option<u32>> + Send {
        ready(Some(self.share))
    }
}

fn trusted(chosen: &Chosen, house: &House, net: Arc<Net>) -> Result<Trusted, StartFault> {
    let small = |key| {
        let found = chosen.count(key)?;
        u8::try_from(found).map_err(|_| ConfigFault::Invalid(key, "a small number"))
    };
    let keep = chosen.word("trust.keepAtReceiver")? == "on";
    let rules = KeepRules {
        window: chosen.span("trust.keepWindow")?,
        time: chosen.span("trust.keepTime")?,
        per_reporter: chosen.count("trust.keepPerReporter")?,
    };
    // The delivered value is a bare zero.
    let floor = chosen.span("trust.firstPaymentWait").or_else(|fault| {
        let none = chosen.word("trust.firstPaymentWait")? == "0";
        none.then_some(Duration::ZERO).ok_or(fault)
    });
    Ok(Trusted {
        settings: trust::Settings {
            undo_time: chosen.span("trust.undoTime")?,
            lift_wait: chosen.span("trust.liftWait")?,
            stop_cancel_age: chosen.span("trust.stopCancelAge")?,
            stop_code_tries: chosen.count("trust.stopCodeTries")?,
            stops_per_network: chosen.count("trust.stopsPerNetwork")?,
            trusted_answer_time: chosen.span("trust.trustedAnswerTime")?,
            hint_max_age: chosen.span("trust.hintMaxAge")?,
        },
        protective: Protective {
            loosen_wait: chosen.span("trust.loosenWait")?,
            trusted_min_level: small("trust.trustedMinLevel")?,
            trusted_for: small("trust.trustedFor")?,
            currency: house.currency,
        },
        notices: NoticeLimits {
            most: small("trust.noticeMax")?,
            life: chosen.span("trust.noticeLife")?,
        },
        reports: ReportSettings {
            window: chosen.span("trust.reportWindow")?,
            deadline: chosen.span("trust.reportDeadline")?,
            keep: keep.then_some(rules),
        },
        pause: chosen.span("trust.warningPause")?,
        share: chosen.tenths("trust.warningShare")?.saturating_mul(10),
        floor: floor?,
        net,
    })
}

fn insight(chosen: &Chosen, house: &House) -> Result<insights::Settings, StartFault> {
    let offset = house.offset_seconds(SystemClock.now())?;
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
    let module = around.live(register, move |around, chosen, house| {
        Ok(trust::TrustModule::new(
            Arc::new(trusted(chosen, &house, around.net.clone())?),
            random_of.clone(),
            trust::Keys::new(&keys.mark),
            trust::Timing::default(),
        ))
    })?;
    let alerts = around.alerts;
    common.delivers::<trust::TrustEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Trust, &database, &alerts, &random);
    let inbox = crate::news::to_trust(module.clone());
    common.receives(Module::Trust, &database, inbox);
    let sweeper = module.clone();
    let work = kit_program::jobs!(jobs, sweeper;
        resume => |ctx| done(Box::pin(sweeper.now().resume(&mut ctx)).await);
    );
    let offer = Offer {
        database,
        module: trust::Storage,
        service: "wallet.v1.TrustService",
        operations: trust::OPERATIONS,
        door: move |host: PerCall<trust::Storage>| {
            let held = module.now();
            let shared = closure::DbDoor(held.clone(), host.clone());
            Beside(trust::DbDoor(held, host), shared)
        },
    };
    Box::pin(common.serve_sharing(offer, &[closure::OPERATIONS], random, work)).await
}

/// A step that did one piece of work is followed by the next one at once.
fn more<E>(did: Result<bool, E>) -> Option<Step> {
    did.ok()
        .map(|did| if did { Step::Busy } else { Step::Idle })
}

/// Does work that stays on one thread, because the compiler cannot see that it may change it.
/// The work in hand goes along: without it nothing could be asked of another module.
async fn staying<W, F>(work: W) -> Option<Step>
where
    W: FnOnce() -> F + Send + 'static,
    F: Future<Output = Option<Step>>,
{
    let (handle, held) = (tokio::runtime::Handle::current(), OnWork::now()?);
    let run = move || handle.block_on(held.during(work()));
    tokio::task::spawn_blocking(run).await.ok().flatten()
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
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let sealed = support::Keys::new(&keys.mark, &keys.seal)
            .ok_or(StartFault::Keys("the keys of the module"))?;
        Ok(support::SupportModule::new(
            Arc::new(Settled {
                settings: settings(chosen, &house)?,
                net: around.net.clone(),
                alerts: around.alerts.clone(),
                languages: crate::supporting::languages(chosen)?,
                articles: rulings::help(release.all())?,
            }),
            sealed,
            Arc::new(SystemClock),
            random_of.clone(),
            database_of.clone(),
        ))
    })?;
    let module = Arc::new(module);
    // The period of the country pack; without one nothing is deleted (`SUP-086`).
    let kept = around.live_released(register, |_, chosen, _| {
        Ok(crate::supporting::complaint_years(chosen))
    })?;
    let alerts = around.alerts;
    common.delivers::<support::SupportEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Support, &database, &alerts, &random);
    let inbox = crate::news::to_support(module.clone());
    common.receives(Module::Support, &database, inbox);
    let held = Arc::new((module.clone(), kept));
    let work = kit_program::jobs!(jobs, held;
        sweep => |ctx| {
            let module = held.0.now();
            staying(move || async move { done(Box::pin(module.sweep(&mut ctx)).await) }).await
        };
        dispute_sweep => |ctx| {
            let module = held.0.now();
            staying(move || async move { done(module.dispute_sweep(&mut ctx).await) }).await
        };
        retention => |ctx| {
            let (module, years) = (held.0.now(), *held.1.now());
            let now = SystemClock.now();
            staying(move || async move {
                done(Box::pin(crate::supporting::retain(&module, &mut ctx, now, years)).await)
            })
            .await
        };
        deliver_next => |ctx| {
            let module = held.0.now();
            staying(move || async move { more(module.deliver_next(&mut ctx).await) }).await
        };
        scan_next => |ctx| {
            let module = held.0.now();
            staying(move || async move { more(module.scan_next(&mut ctx).await) }).await
        };
        assist_next => |ctx| {
            let module = held.0.now();
            staying(move || async move {
                let was = module.assist_next(&mut ctx).await;
                more(was.map(|was| was != support::Assisted::Idle))
            })
            .await
        };
    );
    let offer = Offer {
        database,
        module: support::Storage,
        service: "wallet.v1.SupportService",
        operations: support::OPERATIONS,
        door: move |host: PerCall<support::Storage>| {
            let held = module.now();
            let shared = closure::DbDoor(held.clone(), host.clone());
            Beside(support::DbDoor(held, host), shared)
        },
    };
    Box::pin(common.serve_sharing(offer, &[closure::OPERATIONS], random, work)).await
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
    let jobs = common.jobs(Module::Reach, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        check_access_gaps => |ctx| done(module.now().check_access_gaps(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: reach::Storage,
        service: "wallet.v1.ReachService",
        operations: reach::OPERATIONS,
        door: move |host: PerCall<reach::Storage>| {
            let held = module.now();
            let shared = closure::DbDoor(held.clone(), host.clone());
            Beside(reach::DbDoor(held, host), shared)
        },
    };
    Box::pin(common.serve_sharing(offer, &[closure::OPERATIONS], random, work)).await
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
    let inbox = crate::news::to_insights(module.clone());
    common.receives(Module::Insights, &database, inbox);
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
        renew_all => |ctx| {
            let mut after = None;
            loop {
                let passed = module.now().renew_all(&mut ctx, after.as_deref(), PAGE).await.ok()?;
                after = passed.next;
                if after.is_none() {
                    break Some(Step::Idle);
                }
            }
        };
        check_forecasts => |ctx| done(module.now().check_forecasts(&mut ctx).await);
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
