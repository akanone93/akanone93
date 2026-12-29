// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `marketplace` and what it asks of `consent`, `parties` and `movement`. Offers,
//! rewards and payments of mini apps wait for the operations of the engine and for the
//! documents of `configuration`.

use std::fmt::Write as _;
use std::sync::Arc;

use aws_lc_rs::hmac;
use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Hash, Module, PersonalText, Token, Value, Wire as _};
use kit_db::{Database, DbError, Tx, Work};
use kit_ids::{
    Instant, MandateId, MiniAppId, MovementId, OfferId, PartnerId, PartyId, Random, SystemClock,
};
use kit_money::Money;
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use marketplace::{
    Alert, Audience, Campaigns, ChargeAsk, Company, Consents, Engine, MandateAsk,
    MarketAutomaticCheck, MarketModule, MarketProfile, MarketScope, Notice, Notices, OfferTerms,
    Organisation, Outside, People, PointRate, Profile, Quote, QuoteAsk, RefundAsk, RewardAsk, Sent,
    Settings, Standing, Submitted, Tie, Unavailable,
};

use crate::absent::absent_boxed;
use crate::around::Around;
use crate::net::{Net, step};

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

    fn queue<'t>(&'t self, _: &'t mut Tx<'_>, _: &'t QueueItem) -> Work<'t, (), DbError> {
        // The queue of the staff takes nothing from this module over the network yet: what
        // needs a decision of the staff is not begun.
        Box::pin(core::future::ready(Err(DbError::Unavailable)))
    }

    fn alert<'t>(&'t self, _: &'t mut Tx<'_>, alert: Alert) -> Work<'t, (), DbError> {
        self.alerts.raise(alert.reason);
        Box::pin(core::future::ready(Ok(())))
    }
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
    let module = around.live(register, move |around, _, house| {
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            alerts: around.alerts.clone(),
            hashes: hmac::Key::new(hmac::HMAC_SHA256, &keys.mark),
        });
        // Test shops hold no test money until the institution has said how much.
        let settings = Settings::new(Money::new(house.currency, 0), house.points);
        let clock = Arc::new(SystemClock);
        let module = MarketModule::new(clock, random_of.clone(), settings, peers.clone(), peers)
            .map_err(|key| ConfigFault::Invalid(key, "a value within its bounds"))?;
        Ok(module)
    })?;
    let work = kit_program::jobs!(jobs, module;
        advance_rollouts => |ctx| done(module.now().advance_rollouts(&mut ctx).await);
        deletions_due => |ctx| done(module.now().deletions_due(&mut ctx).await);
        expire_points => |ctx| done(module.now().expire_points(&mut ctx).await);
        expire_requests => |ctx| done(module.now().expire_requests(&mut ctx).await);
        forget_calls => |ctx| done(module.now().forget_calls(&mut ctx).await);
        pay_benefits => |ctx| done(module.now().pay_benefits(&mut ctx).await);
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
        door: move |host| marketplace::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
