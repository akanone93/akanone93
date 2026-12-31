// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `cards` and what it asks of `parties`, `wallets` and `movement`. The processor
//! of the cards is asked for nothing yet: the purposes under which its connector takes a
//! changing call are not registered.

use std::sync::Arc;
use std::time::Duration;

use cards::ports::{
    Alerts, Booked, Booking, CardProcessor, Configuration, Filed, Filing, Funding, Issue, Issued,
    Later, Movements, OnlineOrder, Parties, Payment, Person, ProcessorControls, Product, Products,
    Proof, Reserved, Said, Session, Settings,
};
use cards::{CardModule, Parts};
use kit_contract::Module;
use kit_db::Database;
use kit_ids::{CardId, PartyId, Random, SystemClock};
use kit_money::Money;
use kit_program::alerts::Alerts as StaffAlerts;
use kit_program::ask::{NotDone, confirmation};
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use serde_json::json;

use crate::around::Around;
use crate::net::{APPROVE_ONLINE, Net, step, text};
use crate::rulings;
use standing::absent_boxed;
use standing::{Chosen, House};

/// Everything around `cards`.
struct Peers {
    net: Arc<Net>,
    alerts: StaffAlerts,
    settings: Settings,
    /// Without a document there is no card.
    products: Vec<Product>,
}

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

impl CardProcessor for Peers {
    absent_boxed! { Said::Unconfirmed =>
        issue(&'a Issue) -> Later<'a, Said<Issued>>;
        activate(&'a str, &'a Proof) -> Later<'a, Said<()>>;
        set_state(&'a str, &'a str, &'a str) -> Later<'a, Said<()>>;
        set_controls(&'a str, &'a ProcessorControls) -> Later<'a, Said<()>>;
        decline_online(&'a str) -> Later<'a, Said<()>>;
        fall_back(&'a str, &'a str) -> Later<'a, Said<()>>;
        start_provisioning(&'a str, &'a str, &'a str, &'a str) -> Later<'a, Said<String>>;
        remove_token(&'a str, &'a str) -> Later<'a, Said<()>>;
        move_token(&'a str, &'a str) -> Later<'a, Said<()>>;
        raise_dispute(&'a Filing) -> Later<'a, Said<Filed>>;
        add_evidence(&'a str, &'a [String]) -> Later<'a, Said<()>>;
        withdraw_dispute(&'a str) -> Later<'a, Said<()>>;
        start_session(&'a str, bool, Duration) -> Later<'a, Said<Session>>;
    }
}

impl Parties for Peers {
    // The level of a person, whether it is a child, its devices and the branches are not told
    // to this module.
    absent_boxed! { None => person(PartyId) -> Later<'a, Option<Person>>; }
    absent_boxed! { false =>
        verified_address(PartyId, &'a str) -> Later<'a, bool>;
        has_app(PartyId) -> Later<'a, bool>;
        branch(&'a str) -> Later<'a, bool>;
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
            products: rulings::cards(release)?,
            net: around.net.clone(),
            alerts: around.alerts.clone(),
        });
        let module = CardModule::new(Parts {
            processor: peers.clone(),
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
        door: move |host| cards::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
