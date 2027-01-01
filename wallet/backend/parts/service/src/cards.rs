// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `cards` and what it asks of `parties`, `wallets` and `movement`. The processor of
//! the cards stands in `processor`.

use core::future::ready;
use std::sync::Arc;

use cards::ports::{
    Alerts, Booked, Booking, Configuration, Funding, Later, Movements, OnlineOrder, Parties,
    Payment, Person, Product, Products, Reserved, Said, Settings,
};
use cards::{CardModule, Parts};
use kit_contract::Beside;
use kit_contract::Module;
use kit_contract::shared::{closure, wallet_use};
use kit_db::Database;
use kit_ids::{CardId, PartyId, Random, SystemClock};
use kit_money::Money;
use kit_program::alerts::Alerts as StaffAlerts;
use kit_program::ask::{NotDone, confirmation};
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use serde_json::json;

use crate::around::Around;
use crate::net::{APPROVE_ONLINE, Net, step, text};
use crate::processor::Processor;
use standing::{Chosen, House, absent_boxed};

/// Everything around `cards`.
struct Peers {
    net: Arc<Net>,
    alerts: StaffAlerts,
    settings: Settings,
    /// Without a document there is no card.
    products: Vec<Product>,
    /// Where a card can be collected.
    branches: Vec<String>,
}

/// The purpose under which `parties` gives the name and the address for a card.
const CARD_ISSUE: &str = "card_issue";

fn settings(chosen: &Chosen, house: &House) -> Result<Settings, StartFault> {
    let count = |key| chosen.count(key);
    let country = &house.country;
    // An amount that nobody has set allows nothing.
    let minor = |key| {
        chosen
            .minor_at(key, 0, house.currency.decimals())
            .unwrap_or(0)
    };
    let credit = chosen.word("card.provisionalCredit")?;
    let credit = (credit != "off").then(|| chosen.span("card.provisionalCredit"));
    let topup_card_max = minor("card.topupCardMax");
    Ok(Settings {
        online_fallback: chosen.word("card.onlineFallback")?.to_owned(),
        provisional_credit: credit.transpose()?,
        topup_day_max: minor("card.topupDayMax"),
        topup_card_max,
        new_card_max: minor("card.newCardMax").min(topup_card_max),
        stand_in_payment_max: minor("card.standInPaymentMax"),
        stand_in_day_max: minor("card.standInDayMax"),
        max_per_person: count("card.maxPerPerson")?.into(),
        activation_attempts: count("card.activationAttempts")?,
        delayed_categories: chosen.words("card.delayedCategories"),
        long_hold_categories: chosen.words("card.longHoldCategories"),
        online_approval_lifetime: chosen.span("card.onlineApprovalLifetime")?,
        dispute_window: chosen.span("card.disputeWindow")?,
        evidence_reminder: chosen.span("card.evidenceReminder")?,
        provisional_debit_notice: chosen.span("card.provisionalDebitNotice")?,
        new_card_waiting: chosen.span("card.newCardWaiting")?,
        clearing_tolerance: count("card.clearingTolerance")?,
        request_lifetime: chosen.span("card.requestLifetime")?,
        activation_reminder: chosen.span("card.activationReminder")?,
        activation_lifetime: chosen.span("card.activationLifetime")?,
        renewal_lead: chosen.span("card.renewalLead")?,
        session_lifetime: chosen.span("card.secureSessionLifetime")?,
        single_use_lifetime: chosen.span("card.singleUseLifetime")?,
        unlock_delay: chosen.span("card.categoryUnlockDelay")?,
        temporary_max: chosen.span("card.temporaryMaxDuration")?,
        authorisation_deadline: chosen.span("card.authorisationDeadline")?,
        hold_lifetime: chosen.span("card.holdLifetime")?,
        hold_lifetime_long: chosen.span("card.holdLifetimeLong")?,
        time_zone: house.zone_name.clone(),
        ..Settings::defaults(country)
    })
}

impl Parties for Peers {
    // Nobody tells this module whether a device of the person can confirm now.
    absent_boxed! { false => has_app(PartyId) -> Later<'a, bool>; }

    fn person(&self, party: PartyId) -> Later<'_, Option<Person>> {
        Box::pin(async move {
            let party = party.to_string();
            let (known, names, child) = (
                self.net.masked(&party).await.ok()??,
                self.net.names(&party, CARD_ISSUE).await.ok()?,
                self.net.guarded(&party).await.ok()?,
            );
            let [latin, local] = names;
            Some(Person {
                level: known.level,
                name: local.or_else(|| latin.clone())?,
                latin_name: latin,
                child,
            })
        })
    }

    fn verified_address<'a>(&'a self, party: PartyId, address: &'a str) -> Later<'a, bool> {
        Box::pin(async move {
            let party = party.to_string();
            let found = self.net.address(&party, CARD_ISSUE, address).await;
            matches!(found, Ok(Some(_)))
        })
    }

    fn branch<'a>(&'a self, code: &'a str) -> Later<'a, bool> {
        Box::pin(ready(self.branches.iter().any(|branch| branch == code)))
    }

    fn is_guardian(&self, guardian: PartyId, child: PartyId) -> Later<'_, bool> {
        Box::pin(async move {
            let (guardian, child) = (guardian.to_string(), child.to_string());
            let held = self.net.guardian(&guardian, &child).await;
            held.unwrap_or(false)
        })
    }
}

impl Products for Peers {
    fn all(&self) -> Vec<Product> {
        self.products.clone()
    }

    fn funding<'a>(&'a self, reference: &'a str) -> Later<'a, Option<Funding>> {
        Box::pin(async move {
            let found = self.net.wallet(reference).await.ok()??;
            Some(Funding {
                owner: PartyId::parse(&found.party.filter(|_| found.gives)?).ok()?,
                currency: found.currency,
            })
        })
    }
}

impl Movements for Peers {
    // The engine takes card payments, fees and top-ups with proofs that nobody hands on yet.
    absent_boxed! { Reserved::Unconfirmed => pay(&'a Payment) -> Later<'a, Reserved>; }
    absent_boxed! { Booked::Unconfirmed => book(&'a Booking) -> Later<'a, Booked>; }
    absent_boxed! { Said::Unconfirmed =>
        quote_topup(&'a str, Money) -> Later<'a, Said<Money>>;
        enquire_topup(&'a str) -> Later<'a, Said<bool>>;
    }
    absent_boxed! { None => credit_used(PartyId) -> Later<'a, Option<i64>>; }
    absent_boxed! { false =>
        void(&'a str) -> Later<'a, bool>;
        release(&'a str, Money, &'a str) -> Later<'a, bool>;
        reserve_fee(CardId, &'a str, Money) -> Later<'a, bool>;
        book_fee(CardId) -> Later<'a, bool>;
        release_fee(CardId) -> Later<'a, bool>;
        credit_topup(&'a str, &'a str, Money, Money) -> Later<'a, bool>;
    }

    fn approve_online<'a>(&'a self, order: &'a OnlineOrder) -> Later<'a, Said<()>> {
        Box::pin(async move {
            // Only with the word of the person in the request in hand; a later run has none.
            let Some(given) = confirmation() else {
                return Said::Unconfirmed;
            };
            let body = json!({"cardId": order.card.to_string(), "statement": order.statement,
                "confirmation": given});
            let Ok(key) = step(&["approve_online", &order.key]) else {
                return Said::Unconfirmed;
            };
            match self.net.act(APPROVE_ONLINE, &key, body).await {
                Ok(answer) => match text(&answer, "outcome").as_deref() {
                    Some("MOVEMENT_OUTCOME_KNOWN") => Said::Done(()),
                    _ => Said::Unconfirmed,
                },
                Err(NotDone::Refused(_)) => Said::Refused,
                Err(NotDone::NotSent | NotDone::Unknown(_)) => Said::Unconfirmed,
            }
        })
    }
}

impl Alerts for Peers {
    fn raise(&self, code: &'static str, _: &str) {
        self.alerts.raise(code);
    }
}

impl Configuration for Peers {
    fn settings(&self) -> Settings {
        self.settings.clone()
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    _: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<cards::CardEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Cards, &database, &around.alerts, &random);
    common
        .check(cards::Storage, &database, random.as_ref(), cards::QUERIES)
        .await?;
    let register = include_str!("../../../../registers/settings/cards.json");
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let peers = Arc::new(Peers {
            settings: settings(chosen, &house)?,
            products: rulings::cards(release.all())?,
            branches: chosen.words("card.branches"),
            net: around.net.clone(),
            alerts: around.alerts.clone(),
        });
        let processor = Arc::new(Processor {
            net: around.net.clone(),
            country: house.country.clone(),
        });
        let module = CardModule::new(Parts {
            processor,
            parties: peers.clone(),
            products: peers.clone(),
            money: peers.clone(),
            alerts: peers.clone(),
            configuration: peers,
            clock: Arc::new(SystemClock),
            random: random_of.clone(),
        });
        Ok(module)
    })?;
    let module = Arc::new(module);
    let work = kit_program::jobs!(jobs, module;
        run_due => |ctx| done(module.now().run_due(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: cards::Storage,
        service: "wallet.v1.CardService",
        operations: cards::OPERATIONS,
        door: move |host: PerCall<cards::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(cards::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}
