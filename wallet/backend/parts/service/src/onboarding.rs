// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `onboarding` and what it asks of `parties`, `risk`, `wallets` and `messages`.
//! The register of organisations is asked. None of persons and no supplier of identity checks is
//! joined yet, so that no application gets past its proof of identity: it waits, and nothing is
//! taken for passed.

use core::future::Future;
use std::sync::Arc;

use kit_contract::shared::closure::Obligation;
use kit_contract::shared::queue::{QueueItem, QueueKind};
use kit_contract::{Module, Refused, UuidText, Value};
use kit_db::Database;
use kit_ids::{
    ApplicationId, BusinessDate, CaseId, Clock as _, Instant, OutletId, PartyId, Random, StaffId,
    SystemClock,
};
use kit_program::alerts::Alerts;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use kit_program::shared::together;
use onboarding::{
    Agents, BankCustomer, BankLink, Business, CheckAnswer, CheckRequest, Checks, Consents, EndStep,
    Identity, Leaving, Messages, Notice, OnboardingLinkFactor, OnboardingModule, Pack, Parties,
    Relations, ReviewRating, Rules, ScreenResult, Screening, Secrets, Silent, Staff, Vault,
    Wallets,
};
use serde_json::json;
use standing::{House, Live, Residency, Served, absent};

use crate::around::Around;
use crate::files::Stored;
use crate::journeys::Country;
use crate::net::{Kind, Net, Opening, keyed, review, step, text};

/// What the release says: the country and the institution.
struct Known {
    country: Country,
    house: House,
    served: Served,
    residency: Residency,
}

/// Everything around `onboarding`.
struct Peers {
    net: Arc<Net>,
    known: Arc<Live<Known>>,
    alerts: Alerts,
    stored: Option<Arc<Stored>>,
}

impl Peers {
    fn once(&self) -> Option<UuidText> {
        self.net.fresh()
    }
}

impl Rules for Peers {
    async fn pack(&self) -> Option<Pack> {
        let known = self.known.now();
        let pack = known.country.pack(&known.house, SystemClock.now());
        core::future::ready(pack).await
    }

    async fn place(&self, country: &str, region: Option<&str>) -> Option<Result<(), Refused>> {
        let served = self.known.now().served.holds(country, region);
        let refused = || Refused::of(configuration::ConfigError::PlaceNotServed);
        core::future::ready(Some(if served { Ok(()) } else { Err(refused()) })).await
    }
}

impl Checks for Peers {
    fn certified(&self) -> bool {
        false
    }

    async fn check(&self, _: CheckRequest) -> CheckAnswer {
        core::future::ready(CheckAnswer::Unavailable).await
    }
}

impl Parties for Peers {
    /// The key holds what the applicant wrote: after a stop another spelling makes a new
    /// prospect and does not meet the answer to the old one.
    async fn prospect(
        &self,
        application: ApplicationId,
        name: &str,
        born: &str,
    ) -> Option<PartyId> {
        let key = step(&["prospect", &application.to_string(), name, born]).ok()?;
        let made = self.net.prospect(&key, name, born).await.ok()?;
        PartyId::parse(&made).ok()
    }

    async fn holder_of(&self, number: &str, except: PartyId) -> Option<Option<PartyId>> {
        let known = self.known.now();
        let registers = known.country.registers();
        if registers.is_empty() {
            return None;
        }
        for register in registers {
            let found = self.net.by_identity(register, number).await.ok()?;
            for party in found {
                let party = PartyId::parse(&party).ok()?;
                if party != except {
                    return Some(Some(party));
                }
            }
        }
        Some(None)
    }

    async fn level_of(&self, party: PartyId) -> Option<String> {
        let found = self.net.masked(&party.to_string()).await.ok()??;
        Some(format!("level{}", found.level))
    }

    /// Only a prospect becomes active here: a stop of the relationship is lifted by who set it.
    async fn activate(&self, party: PartyId) -> Option<()> {
        let party = party.to_string();
        let found = self.net.masked(&party).await.ok()??;
        match found.state.as_str() {
            "ACTIVE" => Some(()),
            "PROSPECT" => {
                let key = step(&["activate", &party]).ok()?;
                self.net.activate(&key, &party).await.ok()
            }
            _ => None,
        }
    }

    /// A new key each time: a level can go down and up again, and setting it twice is once.
    async fn set_level(&self, party: PartyId, level: &str) -> Option<()> {
        let key = self.once()?;
        let done = self.net.set_level(&key, &party.to_string(), level).await;
        done.ok()
    }

    absent! { None =>
        record_register(PartyId, &Identity) -> Option<()>;
    }
}

impl Screening for Peers {
    /// `risk` does not say whether a list was matched, so that every open hit needs two persons.
    async fn screen(&self, party: PartyId) -> ScreenResult {
        let Some(key) = self.once() else {
            return ScreenResult::Unavailable;
        };
        match self.net.screened(&key, &party.to_string()).await {
            Ok(true) => ScreenResult::Clear,
            Ok(false) => ScreenResult::Unclear { list: true },
            Err(_) => ScreenResult::Unavailable,
        }
    }

    async fn rating(&self, party: PartyId) -> Option<ReviewRating> {
        let rating = self.net.rating(&party.to_string()).await.ok()?;
        match rating.as_str() {
            "LOW" => Some(ReviewRating::Low),
            "MEDIUM" => Some(ReviewRating::Medium),
            "HIGH" | "PROHIBITED" => Some(ReviewRating::High),
            _ => None,
        }
    }

    async fn high_rating(&self, party: PartyId) -> Option<bool> {
        let rating = self.rating(party).await?;
        Some(rating == ReviewRating::High)
    }
}

impl Wallets for Peers {
    async fn open_first(&self, party: PartyId, application: ApplicationId) -> Option<String> {
        let level = self.level_of(party).await?;
        let owner = party.to_string();
        let known = self.known.now();
        let opening = Opening {
            kind: "CUSTOMER",
            purpose: "MAIN",
            currency: known.house.currency.code(),
            owner: &owner,
            party: Some(&owner),
            owner_kind: "customer",
            level: &level,
            evidence: &[application.to_string()],
        };
        let key = step(&["open_first", &application.to_string()]).ok()?;
        let made = self.net.open_wallet(&key, &opening).await.ok()?;
        Some(made.id)
    }
}

impl Consents for Peers {
    /// Only the version in force can be accepted (`CNS-003`). The key holds what is accepted, so
    /// that a repetition is one record.
    async fn give(
        &self,
        party: PartyId,
        application: ApplicationId,
        language: Option<&str>,
        purpose: &str,
        version: &str,
    ) -> Option<()> {
        let known = self.known.now();
        let text = (known.country).text(purpose, &known.house, SystemClock.now())?;
        let language = language.filter(|language| text.speaks(language))?;
        if text.version.as_str() != version {
            return None;
        }
        let application = application.to_string();
        let key = step(&[purpose, &application, text.text.as_str(), version]).ok()?;
        let party = party.to_string();
        let done = (self.net).accept(&key, &party, purpose, (text, language), &application);
        done.await.ok()
    }

    async fn agreed(&self, party: PartyId, purpose: &str) -> Option<bool> {
        let (party, purpose) = (party.to_string(), purpose.to_ascii_uppercase());
        let said = self.net.consented(&party, &purpose, None, &[]);
        said.await.ok()
    }
}

impl Messages for Peers {
    /// The answer to the applicant is the same whether or not the code has left (`ONB-013`).
    async fn send_code(&self, phone: &str, code: &str) {
        let sent = match self.once() {
            Some(key) => self.net.send_code(&key, phone, code).await.is_ok(),
            None => false,
        };
        if !sent {
            self.alerts.raise("onboarding.codeNotSent");
        }
    }

    // The port names the application and not the person; no text of a closing is needed before
    // a closing can be asked for.
    absent! { () =>
        notify(ApplicationId, Notice) -> ();
        notify_party(PartyId, Notice) -> ();
    }
}

impl Vault for Peers {
    fn watermark(&self, _: &[u8], _: StaffId) -> Option<Vec<u8>> {
        None
    }

    async fn put(&self, sealed: Vec<u8>) -> Option<String> {
        let stored = self.stored.as_ref()?;
        let known = self.known.now();
        let today = known.house.now(SystemClock.now()).0;
        let raise = |alert| self.alerts.raise(alert);
        stored.keep(&known.residency, today, &sealed, raise).await
    }

    async fn get(&self, reference: &str) -> Option<Vec<u8>> {
        let raise = |alert| self.alerts.raise(alert);
        self.stored.as_ref()?.fetch(reference, raise).await
    }

    async fn delete(&self, reference: &str) -> Option<()> {
        self.stored.as_ref()?.remove(reference).await
    }

    absent! { None =>
        delete_after() -> Option<BusinessDate>;
    }
}

impl Staff for Peers {
    async fn overdue(&self, _: ApplicationId) {
        self.alerts.raise("onboarding.reviewOverdue");
        core::future::ready(()).await;
    }

    async fn closure_held(&self, _: CaseId) {
        self.alerts.raise("onboarding.closureHeld");
        core::future::ready(()).await;
    }

    async fn closure_silent(&self, _: CaseId, _: &str) {
        self.alerts.raise("onboarding.closureSilent");
        core::future::ready(()).await;
    }

    async fn queue(
        &self,
        application: ApplicationId,
        party: Option<PartyId>,
        deadline: i64,
    ) -> Option<()> {
        let subject = application.to_string();
        // Another deadline is another review of the same application.
        let what = deadline.to_string();
        let kind = QueueKind::IdentityReview;
        let item = review(kind, &subject, "identity_check", &what)?;
        let item = QueueItem {
            party_id: party,
            deadline_at: Some(Instant::from_unix_millis(deadline).ok()?),
            ..item
        };
        self.net.asking().queue_put(item).await.ok()
    }

    async fn related(&self, staff: StaffId, party: PartyId) -> Option<bool> {
        self.net.own_record(staff, &party.to_string()).await.ok()
    }

    /// Who captured the application the module knows itself. Without a party nobody can say.
    async fn conflicted(
        &self,
        staff: StaffId,
        party: Option<PartyId>,
        _: ApplicationId,
    ) -> Option<bool> {
        self.related(staff, party?).await
    }
}

/// The modules that can hold something of a customer (onboarding.md §4).
const HOLDING: &[Module] = &[
    Module::Wallets,
    Module::Movement,
    Module::Transfers,
    Module::Payments,
    Module::Cards,
    Module::Lending,
    Module::Savings,
    Module::Agents,
    Module::Merchants,
    Module::Business,
    Module::Marketplace,
    Module::Support,
    Module::Trust,
    Module::Reach,
];

/// Why the wallets of a customer who leaves are stopped.
const LEAVING: &str = "relationship_closing";

impl Peers {
    /// Ends what these modules keep, all at the same time. Those without an answer are named.
    async fn end_at(
        &self,
        modules: &[Module],
        (party, closure): (PartyId, CaseId),
        key: [u8; 16],
    ) -> Result<(), Silent> {
        let ends = modules.iter().map(|module| async move {
            let key = keyed(key)?;
            let asking = self.net.asking();
            asking.end_party(*module, party, closure, &key).await
        });
        let answers = together(ends).await.into_iter().zip(modules);
        let silent = answers.filter(|(answer, _)| answer.is_err());
        let silent: Vec<_> = silent.map(|(_, module)| *module).collect();
        if silent.is_empty() {
            Ok(())
        } else {
            Err(Silent(silent))
        }
    }
}

impl Leaving for Peers {
    /// Every module is asked at the same time. One that is silent leaves the whole question
    /// open (`ONB-081`).
    async fn obligations(&self, party: PartyId) -> Result<Vec<Obligation>, Silent> {
        let asking = self.net.asking();
        let all = HOLDING.iter().map(|of| asking.obligations(*of, party));
        let (mut found, mut silent) = (Vec::new(), Vec::new());
        for (answer, module) in together(all).await.into_iter().zip(HOLDING) {
            match answer {
                Ok(mut more) => found.append(&mut more),
                Err(_) => silent.push(*module),
            }
        }
        if silent.is_empty() {
            Ok(found)
        } else {
            Err(Silent(silent))
        }
    }

    async fn restrict(&self, party: PartyId, closure: CaseId, on: bool) -> Option<()> {
        let (party, case) = (party.to_string(), closure.to_string());
        let wallets = self.net.wallets(json!({"partyId": party})).await.ok()?;
        for wallet in wallets.iter().filter(|wallet| wallet.state != "CLOSED") {
            let why = (LEAVING, Some(case.as_str()));
            let done = self.net.stopped_for(&wallet.id, "BOTH", why, on);
            done.await.ok()?;
        }
        Some(())
    }

    async fn end(
        &self,
        step: EndStep,
        party: PartyId,
        closure: CaseId,
        key: [u8; 16],
        history_until: Option<Instant>,
    ) -> Result<(), Silent> {
        let whom = (party, closure);
        let silent = |module| move |_| Silent(vec![module]);
        let id = party.to_string();
        match step {
            EndStep::Wallets => self.end_at(&[Module::Wallets], whom, key).await,
            EndStep::Cards => self.end_at(&[Module::Cards], whom, key).await,
            EndStep::Others => {
                let others = HOLDING.iter().copied();
                let others = others.filter(|of| !matches!(of, Module::Wallets | Module::Cards));
                self.end_at(&others.collect::<Vec<_>>(), whom, key).await
            }
            EndStep::Sessions => {
                let done = self.net.end_access(key, &id, LEAVING, None).await;
                done.map_err(silent(Module::Identity))
            }
            EndStep::Party => {
                let done = self.net.end_relationship(key, &id, LEAVING).await;
                done.map_err(silent(Module::Parties))
            }
            EndStep::Deletion => {
                if history_until.is_some() {
                    // The history stays readable on the phones that are trusted (ONB-076).
                    let done = self.net.end_access(key, &id, LEAVING, history_until).await;
                    done.map_err(silent(Module::Identity))?;
                }
                let done = self.net.relationship_closed(key, &id).await;
                done.map_err(silent(Module::Consent))
            }
        }
    }
}

impl BankLink for Peers {
    absent! { None =>
        find_customers(&str, Option<&str>) -> Option<Vec<BankCustomer>>;
        factor(OnboardingLinkFactor, Option<&str>, Option<&str>) -> Option<bool>;
        record_bank_reference(PartyId, &str) -> Option<()>;
    }
}

impl Agents for Peers {
    /// Who runs an outlet or assists there stands in a relation that `agents` keeps.
    async fn works_at(&self, agent: PartyId, outlet: OutletId) -> Option<bool> {
        let (agent, outlet) = (agent.to_string(), outlet.to_string());
        let held = self.net.relations(&agent).await.ok()?;
        Some(held.iter().any(|held| {
            let role = matches!(held.kind.as_str(), "OPERATES_OUTLET" | "ASSISTANT_OF");
            role && held.from == agent && held.to == outlet
        }))
    }

    absent! { None =>
        own_number(&str, Option<OutletId>, &str) -> Option<bool>;
    }
}

/// An organisation as its register gives it. One without a number of each of its people, or
/// one that no longer works, is not one that can be registered.
fn business(answer: &Value) -> Result<Option<Business>, ()> {
    if !answer.get("found").and_then(Value::as_bool).ok_or(())? {
        return Ok(None);
    }
    if text(answer, "state").ok_or(())? != "active" {
        return Ok(None);
    }
    let numbers = |name: &str| {
        let people = answer.get(name)?.as_array()?.iter();
        let number = |person: &Value| text(person.get("document")?, "number");
        people.map(number).collect::<Option<Vec<_>>>()
    };
    Ok(Some(Business {
        name: text(answer, "legal_name").ok_or(())?,
        owners: numbers("owners").ok_or(())?,
        representatives: numbers("directors").ok_or(())?,
    }))
}

impl Relations for Peers {
    async fn look_up_business(&self, number: &str, country: &str) -> Option<Option<Business>> {
        let content = json!({"country": country, "registration_number": number});
        let found = self
            .net
            .enquire(Kind::Registry, "LookUpBusiness", "registration", &content);
        match found.await.ok()? {
            None => Some(None),
            Some(answer) => business(&answer).ok(),
        }
    }

    /// The key holds the name: the register can give another one when it is asked again.
    async fn organisation(&self, application: ApplicationId, name: &str) -> Option<PartyId> {
        let key = step(&["organisation", &application.to_string(), name]).ok()?;
        let made = self.net.organisation(&key, name).await.ok()?;
        PartyId::parse(&made).ok()
    }

    absent! { None =>
        guardian_proven(PartyId, Option<PartyId>) -> Option<bool>;
        add_guardian(PartyId, PartyId) -> Option<()>;
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<onboarding::OnboardingEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Onboarding, &database, &around.alerts, &random);
    let queries = onboarding::QUERIES;
    common
        .check(onboarding::Storage, &database, random.as_ref(), queries)
        .await?;
    let secrets = Secrets::new(&keys.mark, &keys.seal);
    let secrets = secrets.ok_or(StartFault::Keys("the keys of the module"))?;
    let register = include_str!("../../../../registers/settings/onboarding.json");
    let known = around.live_released(register, |around, chosen, release| {
        Ok(Known {
            country: Country::of(chosen, release)?,
            house: House::of(&around.own, release)?,
            served: Served::of(release),
            residency: Residency::of(release)?,
        })
    })?;
    let peers = Peers {
        net: around.net.clone(),
        known: Arc::new(known),
        alerts: around.alerts.clone(),
        stored: around.stored.clone(),
    };
    let clock = Arc::new(SystemClock);
    let module = OnboardingModule::new(Arc::new(peers), clock, random.clone(), secrets);
    let module = Arc::new(module);
    let inbox = crate::news::to_onboarding(module.clone());
    common.receives(Module::Onboarding, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        sweep => |ctx| done(Box::pin(module.sweep(&mut ctx)).await);
    );
    let offer = Offer {
        database,
        module: onboarding::Storage,
        service: "wallet.v1.OnboardingService",
        operations: onboarding::OPERATIONS,
        door: move |host| onboarding::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use super::*;

    // Verifies: ONB-063 (C).
    #[test]
    fn a_business_is_known_only_while_it_works_and_with_the_numbers_of_its_people() {
        let person = |number: &str| json!({"document": {"number": number}});
        let whole = json!({"found": true, "legal_name": "Ana Trading", "state": "active",
            "directors": [person("7")], "owners": [person("7"), person("8")]});
        let read = business(&whole).unwrap().unwrap();
        assert_eq!(read.name, "Ana Trading");
        assert_eq!(read.owners, ["7", "8"]);
        assert_eq!(read.representatives, ["7"]);
        for state in ["suspended", "dissolved"] {
            let mut ended = whole.clone();
            *ended.pointer_mut("/state").unwrap() = json!(state);
            assert!(business(&ended).unwrap().is_none(), "{state}");
        }
        assert!(business(&json!({"found": false})).unwrap().is_none());
        // An owner without a number is not left out: the whole answer cannot be used.
        let mut partial = whole;
        *partial.pointer_mut("/owners/1").unwrap() = json!({"name": {"display": "B"}});
        assert!(business(&partial).is_err());
    }
}
