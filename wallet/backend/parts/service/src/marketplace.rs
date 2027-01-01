// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `marketplace` and what it asks of `consent`, `parties` and `movement`. Offers,
//! rewards and payments of mini apps wait for the operations of the engine and for the
//! documents of `configuration`.

use std::fmt::Write as _;
use std::sync::Arc;

use aws_lc_rs::hmac;
use kit_contract::Beside;
use kit_contract::shared::closure;
use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Hash, Module, PersonalText, Token, Value, Wire as _};
use kit_db::{Database, DbError, Tx, Work};
use kit_ids::{
    Clock as _, Instant, MandateId, MiniAppId, MovementId, OfferId, PartnerId, PartyId, Random,
    SystemClock,
};
use kit_money::{Currency, Money};
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use marketplace::{
    Alert, Audience, Campaigns, ChargeAsk, Company, Consents, Engine, MandateAsk,
    MarketAutomaticCheck, MarketModule, MarketProfile, MarketScope, Notice, Notices, OfferTerms,
    Organisation, Outside, People, PointRate, Profile, Quote, QuoteAsk, RankingFact, RankingRule,
    RefundAsk, RewardAsk, Sent, Settings, Standing, Submitted, Thresholds, Tie, Unavailable,
};
use standing::{Chosen, House};

use crate::around::Around;
use crate::net::{Net, step};
use standing::absent_boxed;

/// Everything around `marketplace`.
struct Peers {
    net: Arc<Net>,
    alerts: Alerts,
    hashes: hmac::Key,
}

fn down(_: NotDone) -> Unavailable {
    Unavailable
}

impl Consents for Peers {
    // A consent names the text that the person has read, which this port does not say.
    absent_boxed! { Err(Unavailable) =>
        give(PartyId, PartnerId, MarketScope, &'a str) -> Work<'a, String, Unavailable>;
    }

    fn consented(
        &self,
        person: PartyId,
        partner: PartnerId,
        scope: MarketScope,
    ) -> Work<'_, bool, Unavailable> {
        Box::pin(async move {
            let (person, partner) = (person.to_string(), partner.to_string());
            let scope = [scope.code()];
            let given = self
                .net
                .consented(&person, "PARTNER_SHARE", Some(&partner), &scope);
            given.await.map_err(down)
        })
    }
}

impl People for Peers {
    absent_boxed! { Err(Unavailable) =>
        profile(PartyId, &'a [MarketScope]) -> Work<'a, MarketProfile, Unavailable>;
        newcomer(PartyId) -> Work<'a, Option<bool>, Unavailable>;
        ties(PartyId, PartyId) -> Work<'a, Option<Vec<Tie>>, Unavailable>;
        registered_name(PartyId) -> Work<'a, Option<PersonalText>, Unavailable>;
    }

    fn in_order(&self, person: PartyId) -> Work<'_, bool, Unavailable> {
        Box::pin(async move {
            let found = self.net.masked(&person.to_string()).await.map_err(down)?;
            Ok(found.is_some_and(|party| party.active()))
        })
    }

    fn verifies<'a>(
        &'a self,
        public_key: &'a str,
        text: &'a str,
        signature: &'a [u8],
    ) -> Work<'a, Option<bool>, Unavailable> {
        let signed = crate::signed::p256(public_key, text, signature);
        Box::pin(core::future::ready(Ok(Some(signed))))
    }
}

impl Notices for Peers {
    absent_boxed! { Err(Unavailable) =>
        notify(PartnerId, &'a Notice) -> Work<'a, bool, Unavailable>;
    }
}

impl Engine for Peers {
    absent_boxed! { Err(Unavailable) =>
        quote(&'a QuoteAsk) -> Work<'a, Quote, Unavailable>;
        refund(&'a RefundAsk) -> Work<'a, Sent, Unavailable>;
        charge(&'a ChargeAsk) -> Work<'a, Sent, Unavailable>;
        reward(&'a RewardAsk) -> Work<'a, Sent, Unavailable>;
        fee_of(MovementId, PartyId) -> Work<'a, Option<Money>, Unavailable>;
        put_mandate(&'a MandateAsk) -> Work<'a, (), Unavailable>;
    }

    fn end_mandate(&self, mandate: MandateId) -> Work<'_, (), Unavailable> {
        Box::pin(async move {
            let mandate = mandate.to_string();
            let key = step(&["end_mandate", &mandate]).map_err(down)?;
            self.net.end_mandate(&key, &mandate).await.map_err(down)
        })
    }
}

impl Campaigns for Peers {
    absent_boxed! { Err(Unavailable) =>
        terms(&'a Code) -> Work<'a, Option<OfferTerms>, Unavailable>;
        audience_of(PartyId) -> Work<'a, Option<Profile>, Unavailable>;
        audience_page(&'a Audience, Option<PartyId>) -> Work<'a, Vec<PartyId>, Unavailable>;
        market(PartyId, OfferId) -> Work<'a, (), Unavailable>;
        not_granted(PartyId, OfferId) -> Work<'a, (), Unavailable>;
        hand_code(PartyId, OfferId, &'a Token) -> Work<'a, (), Unavailable>;
        point_rate() -> Work<'a, Option<PointRate>, Unavailable>;
        report_points(Instant, Money, Money) -> Work<'a, (), Unavailable>;
    }

    fn may_market(&self, person: PartyId) -> Work<'_, bool, Unavailable> {
        Box::pin(async move {
            let person = person.to_string();
            let given = self.net.consented(&person, "MARKETING", None, &[]).await;
            given.map_err(down)
        })
    }

    fn keyed_hash<'a>(&'a self, text: &'a str) -> Work<'a, Hash, Unavailable> {
        let mut hash = String::new();
        for byte in hmac::sign(&self.hashes, text.as_bytes()).as_ref() {
            // Writing to a text never fails.
            let _ = write!(hash, "{byte:02x}");
        }
        let hash = Hash::accept(Value::from(hash)).map_err(|_| Unavailable);
        Box::pin(core::future::ready(hash))
    }
}

impl Outside for Peers {
    // The day of birth is not registered for this module; the checks and the files of mini
    // apps belong to the plugin platform.
    absent_boxed! { Err(Unavailable) =>
        age(PartyId) -> Work<'a, Option<u32>, Unavailable>;
        check(&'a Submitted) -> Work<'a, Vec<(MarketAutomaticCheck, bool)>, Unavailable>;
        served(MiniAppId, u32) -> Work<'a, Option<Hash>, Unavailable>;
    }

    fn organisation(&self, organisation: PartyId) -> Work<'_, Organisation, Unavailable> {
        Box::pin(async move {
            let found = self.net.masked(&organisation.to_string()).await;
            let found = found.map_err(down)?.filter(|party| party.organisation);
            let standing = found.map_or(Standing::Unknown, |party| match party.state.as_str() {
                "ACTIVE" => Standing::Active,
                "RESTRICTED" => Standing::Restricted,
                "CLOSED" | "ERASED" => Standing::Closed,
                _ => Standing::Unknown,
            });
            Ok(Organisation {
                standing,
                shop: None,
            })
        })
    }
}

impl Company for Peers {
    fn holds<'a>(
        &'a self,
        organisation: PartyId,
        person: PartyId,
        right: &'static str,
    ) -> Work<'a, bool, Unavailable> {
        Box::pin(async move {
            let (person, organisation) = (person.to_string(), organisation.to_string());
            let held = self.net.right(&person, &organisation, right).await;
            held.map_err(down)
        })
    }

    fn queue<'a>(&'a self, item: &'a QueueItem) -> Work<'a, (), Unavailable> {
        Box::pin(async move {
            let put = self.net.asking().queue_put(item.clone());
            put.await.map_err(down)
        })
    }

    fn alert<'t>(&'t self, _: &'t mut Tx<'_>, alert: Alert) -> Work<'t, (), DbError> {
        self.alerts.raise(alert.reason);
        Box::pin(core::future::ready(Ok(())))
    }
}

/// The steps of `1%, 10%, 50%, 100%` in parts per million.
fn rollout_steps(chosen: &Chosen) -> Option<Vec<i32>> {
    let part = |step: &String| {
        let percent: i32 = step.strip_suffix('%')?.parse().ok()?;
        percent.checked_mul(10_000)
    };
    let steps = chosen.words("market.rolloutSteps");
    steps.iter().map(part).collect()
}

/// The order of the list that is in force now; `listed` is the one without a rule.
fn rankings(chosen: &Chosen, today: Instant) -> Option<Vec<RankingRule>> {
    let words = chosen.words("market.rankingRule");
    if words.iter().map(String::as_str).eq(["listed"]) {
        return Some(Vec::new());
    }
    let fact = |word: &String| match word.as_str() {
        "newest" => Some(RankingFact::Newest),
        "youngest" => Some(RankingFact::Youngest),
        _ => None,
    };
    let facts: Vec<_> = words.iter().map(fact).collect::<Option<_>>()?;
    let rule = RankingRule { from: today, facts };
    (!rule.facts.is_empty()).then(|| vec![rule])
}

/// The settings in force at this moment.
fn settings(
    chosen: &Chosen,
    (main, points): (Currency, Currency),
    (today, ahead): (Instant, i32),
) -> Result<Settings, ConfigFault> {
    let wrong = |key| ConfigFault::Invalid(key, "a value within its bounds");
    let days = |key: &'static str| {
        let days = chosen.span(key)?.as_secs() / 86_400;
        u32::try_from(days).map_err(|_| wrong(key))
    };
    // Test shops hold no test money until the institution has said how much.
    let mut read = Settings::new(Money::new(main, 0), points);
    read.review_days = days("market.reviewPeriod")?;
    read.grace_days = days("market.reviewGrace")?;
    read.rollout_steps = rollout_steps(chosen).ok_or(wrong("market.rolloutSteps"))?;
    read.step_seconds = chosen.seconds("market.rolloutStepTime")?;
    let share = chosen.tenths("market.stopErrorShare")?.checked_mul(1_000);
    read.stop = Thresholds {
        error_share: share.ok_or(wrong("market.stopErrorShare"))?,
        complaints: chosen.count("market.stopComplaintCount")?,
    };
    read.stop_min_calls = chosen.count("market.stopMinCalls")?;
    read.stop_window_seconds = chosen.seconds("market.stopWindow")?;
    read.code_seconds = chosen.seconds("market.codeLifetime")?;
    read.request_seconds = chosen.seconds("market.requestLifetime")?;
    read.deletion_days = days("market.deletionDays")?;
    read.notice_retry_seconds = chosen.seconds("market.noticeRetry")?;
    read.benefit_hold_days = days("market.benefitHold")?;
    read.points_lifetime_days = days("market.pointsLifetime")?;
    read.expiry_notice_days = days("market.expiryNotice")?;
    read.min_redeem = chosen.count("market.minRedeem")?;
    read.coupon_attempts = chosen.count("market.couponAttempts")?;
    read.referral_max = chosen.count("market.referralMax")?;
    read.referral_window_days = days("market.referralWindow")?;
    // Without a value of the country no referral earns anything.
    let least = chosen.minor_at("market.referralMinAmount", 0, main.decimals());
    read.referral_min_amount = least.map(|units| Money::new(main, units));
    read.end_refund_days = days("market.endRefundDays")?;
    read.paid_places_max = chosen.count("market.paidPlacesMax")?;
    read.ranking_rules = rankings(chosen, today).ok_or(wrong("market.rankingRule"))?;
    read.utc_offset_minutes = ahead;
    Ok(read)
}

/// The begin of this day and the minutes by which the clock of the institution is ahead: the
/// opening hours of shops are those of the institution.
fn today(house: &House, now: Instant) -> Result<(Instant, i32), ConfigFault> {
    let wrong = ConfigFault::Invalid("calendar.timeZone", "a time zone");
    let ahead = i32::try_from(house.offset_seconds(now)?.div_euclid(60));
    let start = house.starts(house.now(now).0);
    Ok((
        start.ok_or(wrong)?,
        ahead.map_err(|_| ConfigFault::Invalid("calendar.timeZone", "a time zone"))?,
    ))
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<marketplace::MarketEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Marketplace, &database, &around.alerts, &random);
    common
        .check(
            marketplace::Storage,
            &database,
            random.as_ref(),
            marketplace::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/marketplace.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live(register, move |around, chosen, house| {
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            alerts: around.alerts.clone(),
            hashes: hmac::Key::new(hmac::HMAC_SHA256, &keys.mark),
        });
        let clock = Arc::new(SystemClock);
        let today = today(&house, clock.now())?;
        let settings = settings(chosen, (house.currency, house.points), today)?;
        let module = MarketModule::new(clock, random_of.clone(), settings, peers.clone(), peers)
            .map_err(|key| ConfigFault::Invalid(key, "a value within its bounds"))?;
        Ok(module)
    })?;
    let inbox = crate::news::to_marketplace(module.clone());
    common.receives(Module::Marketplace, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        advance_rollouts => |ctx| done(module.now().advance_rollouts(&mut ctx).await);
        deletions_due => |ctx| done(module.now().deletions_due(&mut ctx).await);
        expire_points => |ctx| done(module.now().expire_points(&mut ctx).await);
        expire_requests => |ctx| done(module.now().expire_requests(&mut ctx).await);
        forget_calls => |ctx| done(module.now().forget_calls(&mut ctx).await);
        pay_benefits => |ctx| done(module.now().pay_benefits(&mut ctx).await);
        queue_reviews => |ctx| done(module.now().queue_reviews(&mut ctx).await);
        report_points_value => |ctx| done(module.now().report_points_value(&mut ctx).await);
        send_marketing => |ctx| done(module.now().send_marketing(&mut ctx).await);
        send_notices => |ctx| done(module.now().send_notices(&mut ctx).await);
        settle_referrals => |ctx| done(module.now().settle_referrals(&mut ctx).await);
        suspend_overdue => |ctx| done(module.now().suspend_overdue(&mut ctx).await);
        wind_down => |ctx| done(module.now().wind_down(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: marketplace::Storage,
        service: "wallet.v1.MarketService",
        operations: marketplace::OPERATIONS,
        door: move |host: PerCall<marketplace::Storage>| {
            let held = module.now();
            let shared = closure::DbDoor(held.clone(), host.clone());
            Beside(marketplace::DbDoor(held, host), shared)
        },
    };
    Box::pin(common.serve_sharing(offer, &[closure::OPERATIONS], random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test fails loudly"
    )]

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/marketplace.json");

    fn read(register: &str) -> Result<Settings, ConfigFault> {
        let currency = |code| Currency::parse(code).unwrap();
        let today = Instant::parse("2026-03-10T00:00:00.000Z").unwrap();
        let chosen = Chosen::delivered(register).unwrap();
        settings(&chosen, (currency("ETB"), currency("XAF")), (today, 180))
    }

    // Verifies: CFG-116 (U).
    #[test]
    fn the_program_reads_every_setting_of_the_marketplace() {
        let delivered = read(REGISTER).unwrap();
        delivered.check().unwrap();
        let mut expected = Settings::new(delivered.test_balance, delivered.points_currency);
        // The clock of the institution counts for opening hours, not that of the world.
        expected.utc_offset_minutes = 180;
        assert_eq!(delivered, expected);
        let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        let changed = [
            ("market.reviewPeriod", "100 d"),
            ("market.reviewGrace", "31 d"),
            ("market.rolloutSteps", "2%, 100%"),
            ("market.rolloutStepTime", "2 h"),
            ("market.stopErrorShare", "2.5%"),
            ("market.stopComplaintCount", "11"),
            ("market.stopMinCalls", "201"),
            ("market.stopWindow", "16 min"),
            ("market.codeLifetime", "61 s"),
            ("market.deletionDays", "32 d"),
            ("market.requestLifetime", "17 min"),
            ("market.noticeRetry", "73 h"),
            ("market.benefitHold", "0"),
            ("market.pointsLifetime", "731 d"),
            ("market.expiryNotice", "33 d"),
            ("market.minRedeem", "101 points"),
            ("market.couponAttempts", "6"),
            ("market.referralMax", "12"),
            ("market.referralMinAmount", "5 in the main unit"),
            ("market.referralWindow", "34 d"),
            ("market.endRefundDays", "61 d"),
            ("market.paidPlacesMax", "0"),
            ("market.rankingRule", "youngest, newest"),
        ];
        for row in register["settings"].as_array_mut().unwrap() {
            let key = row["keys"][0].as_str().unwrap().to_owned();
            let to = changed.iter().find(|(of, _)| *of == key);
            row["default"] = to.unwrap().1.into();
        }
        let now = read(&register.to_string()).unwrap();
        now.check().unwrap();
        let days = [now.review_days, now.grace_days, now.deletion_days];
        assert_eq!(days, [100, 31, 32]);
        assert_eq!(now.rollout_steps, [20_000, 1_000_000]);
        assert_eq!((now.step_seconds, now.stop_window_seconds), (7_200, 960));
        assert_eq!((now.stop.error_share, now.stop.complaints), (25_000, 11));
        assert_eq!((now.stop_min_calls, now.code_seconds), (201, 61));
        assert_eq!(
            (now.request_seconds, now.notice_retry_seconds),
            (1_020, 262_800)
        );
        assert_eq!((now.benefit_hold_days, now.points_lifetime_days), (0, 731));
        assert_eq!((now.expiry_notice_days, now.min_redeem), (33, 101));
        assert_eq!((now.coupon_attempts, now.referral_max), (6, 12));
        assert_eq!(now.referral_min_amount.unwrap().minor_units(), 500);
        assert_eq!((now.referral_window_days, now.end_refund_days), (34, 61));
        assert_eq!(now.paid_places_max, 0);
        let order = [RankingFact::Youngest, RankingFact::Newest];
        assert_eq!(now.ranking_rules.first().unwrap().facts, order);
    }

    // Verifies: CFG-116 (U).
    #[test]
    fn a_step_or_an_order_that_nobody_knows_stops_the_program() {
        for (from, to) in [
            ("1%, 10%, 50%, 100%", "1%, some, 100%"),
            ("1%, 10%, 50%, 100%", "1%, 3000000%"),
            ("\"listed\"", "\"cheapest\""),
            ("\"listed\"", "\"listed, newest\""),
        ] {
            assert!(REGISTER.contains(from), "{from}");
            assert!(read(&REGISTER.replacen(from, to, 1)).is_err(), "{to}");
        }
    }
}
