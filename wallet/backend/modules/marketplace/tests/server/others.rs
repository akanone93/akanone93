// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `parties`, `merchants`, `business`, `operations` and the platform are in these tests.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Hash, PersonalText, Refused, Token};
use kit_db::{DbError, Tx, Work};
use kit_ids::{
    Instant, MandateId, MiniAppId, MovementId, OfferId, PartnerId, PartyId, QuoteId, ShopId,
};
use kit_money::Money;
use marketplace::{
    Alert, Company, Consents, MarketAutomaticCheck, MarketProfile, MarketScope, Notice, Notices,
    Organisation, Outside, People, Standing, Submitted, Tie, Unavailable,
};
use marketplace::{Audience, Campaigns, OfferTerms, PointRate, Profile, RewardAsk};
use marketplace::{ChargeAsk, Engine, MandateAsk, Quote, QuoteAsk, RefundAsk, Sent};

pub(crate) const SHOP: &str = "sto_01jv000000e00800000000000a";

/// What the others answer; a test changes it.
#[expect(clippy::struct_excessive_bools, reason = "switches of a stand-in")]
pub(crate) struct Said {
    pub(crate) standing: Standing,
    pub(crate) shop: bool,
    /// Names under which single organisations are registered.
    pub(crate) names: std::collections::BTreeMap<String, String>,
    pub(crate) age: Option<u32>,
    /// The checks that fail, and those that are not run.
    pub(crate) failed: Vec<MarketAutomaticCheck>,
    pub(crate) missing: Vec<MarketAutomaticCheck>,
    pub(crate) served: BTreeMap<(String, u32), String>,
    pub(crate) refused_rights: BTreeSet<&'static str>,
    pub(crate) queued: Vec<QueueItem>,
    pub(crate) queue_silent: bool,
    pub(crate) alerts: Vec<Alert>,
    /// Scopes to which `consent` says no.
    pub(crate) withheld: BTreeSet<MarketScope>,
    /// Scopes taken back in `consent` while `parties` reads the profile.
    pub(crate) taken_back: BTreeSet<MarketScope>,
    /// Runs once while `consent` is asked: what happens between a check and the answer.
    pub(crate) at_check: Option<Box<dyn FnOnce() + Send>>,
    pub(crate) out_of_order: bool,
    pub(crate) notices: Vec<(PartnerId, Notice)>,
    pub(crate) unconfirmed: bool,
    pub(crate) refunds: Vec<RefundAsk>,
    pub(crate) charges: Vec<ChargeAsk>,
    pub(crate) mandates_ended: Vec<MandateId>,
    /// The engine refuses with `WLT-1003`.
    pub(crate) no_cover: bool,
    /// The engine does not answer.
    pub(crate) engine_down: bool,
    /// The approved releases of `configuration` by their code.
    pub(crate) terms: BTreeMap<String, OfferTerms>,
    /// What `parties` knows for audiences; nothing is unknown.
    pub(crate) profile: Option<Profile>,
    pub(crate) audience: Vec<PartyId>,
    /// Who consents to marketing.
    pub(crate) marketing: BTreeSet<PartyId>,
    pub(crate) marketed: Vec<(PartyId, OfferId)>,
    pub(crate) not_granted: Vec<(PartyId, OfferId)>,
    pub(crate) codes: Vec<(PartyId, OfferId, String)>,
    pub(crate) rate: Option<PointRate>,
    pub(crate) reports: Vec<(Money, Money)>,
    pub(crate) rewards: Vec<RewardAsk>,
    /// The fees that `movement` knows, by movement and payer.
    pub(crate) fees: BTreeMap<(MovementId, PartyId), Money>,
    /// What `parties` says of new persons and of what two share.
    pub(crate) newcomer: Option<bool>,
    pub(crate) ties: Option<Vec<Tie>>,
    /// The signature that holds.
    pub(crate) signature: Option<Vec<u8>>,
    /// The marketing channel does not answer.
    pub(crate) market_down: bool,
}

pub(crate) struct Others(Mutex<Said>);

impl Others {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Said {
            names: std::collections::BTreeMap::new(),
            standing: Standing::Active,
            shop: true,
            age: Some(30),
            failed: Vec::new(),
            missing: Vec::new(),
            served: BTreeMap::new(),
            refused_rights: BTreeSet::new(),
            queued: Vec::new(),
            queue_silent: false,
            alerts: Vec::new(),
            withheld: BTreeSet::new(),
            taken_back: BTreeSet::new(),
            at_check: None,
            out_of_order: false,
            notices: Vec::new(),
            unconfirmed: false,
            refunds: Vec::new(),
            charges: Vec::new(),
            mandates_ended: Vec::new(),
            no_cover: false,
            engine_down: false,
            terms: BTreeMap::new(),
            profile: None,
            audience: Vec::new(),
            marketing: BTreeSet::new(),
            marketed: Vec::new(),
            not_granted: Vec::new(),
            codes: Vec::new(),
            rate: None,
            reports: Vec::new(),
            rewards: Vec::new(),
            fees: BTreeMap::new(),
            market_down: false,
            signature: Some(b"good".to_vec()),
            newcomer: Some(true),
            ties: Some(Vec::new()),
        }))
    }

    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap()
    }

    pub(crate) fn alerts(&self) -> Vec<&'static str> {
        self.said().alerts.iter().map(|a| a.reason).collect()
    }
}

fn done<'a, T: Send + 'a, E: Send + 'a>(value: T) -> Work<'a, T, E> {
    Box::pin(core::future::ready(Ok(value)))
}

impl Outside for Others {
    fn organisation(&self, _: PartyId) -> Work<'_, Organisation, Unavailable> {
        let said = self.said();
        let shop = said.shop.then(|| ShopId::parse(SHOP).unwrap());
        done(Organisation {
            standing: said.standing,
            shop,
        })
    }

    fn age(&self, _: PartyId) -> Work<'_, Option<u32>, Unavailable> {
        done(self.said().age)
    }

    fn check<'a>(
        &'a self,
        _: &'a Submitted,
    ) -> Work<'a, Vec<(MarketAutomaticCheck, bool)>, Unavailable> {
        use MarketAutomaticCheck as C;
        let said = self.said();
        let all = [
            C::Signature,
            C::AddressList,
            C::ForbiddenCalls,
            C::Size,
            C::Performance,
            C::Accessibility,
        ];
        let run = all.into_iter().filter(|c| !said.missing.contains(c));
        done(run.map(|c| (c, !said.failed.contains(&c))).collect())
    }

    fn served(&self, mini_app: MiniAppId, version: u32) -> Work<'_, Option<Hash>, Unavailable> {
        let said = self.said();
        let served = said.served.get(&(mini_app.to_string(), version));
        done(served.map(|hash| Hash::parse(hash).unwrap()))
    }
}

impl Consents for Others {
    fn give<'a>(
        &'a self,
        _: PartyId,
        _: PartnerId,
        scope: MarketScope,
        _: &'a str,
    ) -> Work<'a, String, Unavailable> {
        done(format!("cns.{}", scope.code()))
    }

    fn consented(
        &self,
        _: PartyId,
        _: PartnerId,
        scope: MarketScope,
    ) -> Work<'_, bool, Unavailable> {
        let hook = self.said().at_check.take();
        if let Some(hook) = hook {
            hook();
        }
        done(!self.said().withheld.contains(&scope))
    }
}

impl People for Others {
    fn in_order(&self, _: PartyId) -> Work<'_, bool, Unavailable> {
        done(!self.said().out_of_order)
    }

    /// Sends everything, whatever was asked.
    fn profile<'a>(
        &'a self,
        _: PartyId,
        _: &'a [MarketScope],
    ) -> Work<'a, MarketProfile, Unavailable> {
        let mut said = self.said();
        let later = std::mem::take(&mut said.taken_back);
        said.withheld.extend(later);
        let text = || Some(PersonalText::new("A sample name".to_owned()));
        done(MarketProfile {
            name: text(),
            phone: text(),
            email: text(),
            age_over_18: Some(true),
            address: text(),
            level: Some(Code::parse("sample.code").unwrap()),
        })
    }

    fn newcomer(&self, _: PartyId) -> Work<'_, Option<bool>, Unavailable> {
        done(self.said().newcomer)
    }

    fn ties(&self, _: PartyId, _: PartyId) -> Work<'_, Option<Vec<Tie>>, Unavailable> {
        done(self.said().ties.clone())
    }

    fn verifies<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        signature: &'a [u8],
    ) -> Work<'a, Option<bool>, Unavailable> {
        done(self.said().signature.as_ref().map(|good| good == signature))
    }

    fn registered_name(&self, party: PartyId) -> Work<'_, Option<PersonalText>, Unavailable> {
        let named = self.said().names.get(&party.to_string()).cloned();
        done(Some(PersonalText::new(
            named.unwrap_or_else(|| "A sample name".to_owned()),
        )))
    }
}

impl Notices for Others {
    fn notify<'a>(&'a self, partner: PartnerId, notice: &'a Notice) -> Work<'a, bool, Unavailable> {
        let mut said = self.said();
        said.notices.push((partner, notice.clone()));
        done(!said.unconfirmed)
    }
}

kit_contract::module_errors! {
    /// What the engine of these tests refuses.
    pub enum NoCover(kit_errors::codes::ledger::Ledger) {
        /// Not enough money.
        Funds = INSUFFICIENT_FUNDS, FailedPrecondition, No;
    }
}

impl Engine for Others {
    fn quote<'a>(&'a self, _: &'a QuoteAsk) -> Work<'a, Quote, Unavailable> {
        done(Quote {
            id: QuoteId::parse(&crate::world::id("qte", "0a")).unwrap(),
            expires_at: Instant::parse("2099-01-01T00:00:00.000Z").unwrap(),
        })
    }

    fn refund<'a>(&'a self, ask: &'a RefundAsk) -> Work<'a, Sent, Unavailable> {
        let mut said = self.said();
        if said.engine_down {
            return Box::pin(core::future::ready(Err(Unavailable)));
        }
        if said.no_cover {
            let refused = Refused::of(NoCover::Funds);
            return done(Sent::Refused(Box::new(refused)));
        }
        said.refunds.push(*ask);
        done(Sent::Accepted)
    }

    fn charge<'a>(&'a self, ask: &'a ChargeAsk) -> Work<'a, Sent, Unavailable> {
        self.said().charges.push(ask.clone());
        done(Sent::Accepted)
    }

    fn reward<'a>(&'a self, ask: &'a RewardAsk) -> Work<'a, Sent, Unavailable> {
        let mut said = self.said();
        if said.engine_down {
            return Box::pin(core::future::ready(Err(Unavailable)));
        }
        if said.no_cover {
            let refused = Refused::of(NoCover::Funds);
            return done(Sent::Refused(Box::new(refused)));
        }
        said.rewards.push(*ask);
        done(Sent::Accepted)
    }

    fn fee_of(&self, movement: MovementId, payer: PartyId) -> Work<'_, Option<Money>, Unavailable> {
        done(self.said().fees.get(&(movement, payer)).copied())
    }

    fn put_mandate<'a>(&'a self, _: &'a MandateAsk) -> Work<'a, (), Unavailable> {
        done(())
    }

    fn end_mandate(&self, mandate: MandateId) -> Work<'_, (), Unavailable> {
        self.said().mandates_ended.push(mandate);
        done(())
    }
}

impl Company for Others {
    fn holds<'a>(
        &'a self,
        _: PartyId,
        _: PartyId,
        right: &'static str,
    ) -> Work<'a, bool, Unavailable> {
        done(!self.said().refused_rights.contains(right))
    }

    fn queue<'a>(&'a self, item: &'a QueueItem) -> Work<'a, (), Unavailable> {
        let mut said = self.said();
        if said.queue_silent {
            return Box::pin(core::future::ready(Err(Unavailable)));
        }
        said.queued.push(item.clone());
        done(())
    }

    fn alert<'t>(&'t self, _: &'t mut Tx<'_>, alert: Alert) -> Work<'t, (), DbError> {
        self.said().alerts.push(alert);
        done(())
    }
}

impl Campaigns for Others {
    fn terms<'a>(&'a self, terms: &'a Code) -> Work<'a, Option<OfferTerms>, Unavailable> {
        done(self.said().terms.get(terms.as_str()).cloned())
    }

    fn audience_of(&self, _: PartyId) -> Work<'_, Option<Profile>, Unavailable> {
        done(self.said().profile.clone())
    }

    fn audience_page<'a>(
        &'a self,
        _: &'a Audience,
        after: Option<PartyId>,
    ) -> Work<'a, Vec<PartyId>, Unavailable> {
        let said = self.said();
        let later = said.audience.iter().copied();
        done(later.filter(|p| after.is_none_or(|a| *p > a)).collect())
    }

    fn may_market(&self, person: PartyId) -> Work<'_, bool, Unavailable> {
        done(self.said().marketing.contains(&person))
    }

    fn market(&self, person: PartyId, offer: OfferId) -> Work<'_, (), Unavailable> {
        if self.said().market_down {
            return Box::pin(core::future::ready(Err(Unavailable)));
        }
        self.said().marketed.push((person, offer));
        done(())
    }

    fn not_granted(&self, person: PartyId, offer: OfferId) -> Work<'_, (), Unavailable> {
        self.said().not_granted.push((person, offer));
        done(())
    }

    fn hand_code<'a>(
        &'a self,
        person: PartyId,
        offer: OfferId,
        code: &'a Token,
    ) -> Work<'a, (), Unavailable> {
        let code = code.as_str().to_owned();
        self.said().codes.push((person, offer, code));
        done(())
    }

    fn keyed_hash<'a>(&'a self, text: &'a str) -> Work<'a, Hash, Unavailable> {
        done(keyed(text))
    }

    fn point_rate(&self) -> Work<'_, Option<PointRate>, Unavailable> {
        done(self.said().rate)
    }

    fn report_points(&self, _: Instant, open: Money, pending: Money) -> Work<'_, (), Unavailable> {
        self.said().reports.push((open, pending));
        done(())
    }
}

/// The keyed hash of the tests: not a secret, only stable and different for each text.
pub(crate) fn keyed(text: &str) -> Hash {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let part = |seed: u8| {
        let mut hasher = DefaultHasher::new();
        (seed, text).hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    };
    Hash::parse(&[1, 2, 3, 4].map(part).concat()).unwrap()
}
