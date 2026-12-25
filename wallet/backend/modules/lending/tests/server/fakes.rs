// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stand-ins for the parts that the module asks, with switches for what goes wrong.

use core::future::ready;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use kit_ids::{ApplicationId, DeviceId, PartyId};
use kit_money::{Currency, Ppm};
use lending::cost::CostMethod;
use lending::ports::{
    Bureau, Catalogue, Consent, Facts, History, Later, Notices, Parties, Right, Risk, RiskAnswer,
    RiskAsk, Stores,
};
use lending::product::{Caps, Product, StoreRule, Terms};
use lending::schedule::DayCount;
use lending::{LendingInterestMethod, LendingProductKind, LendingRhythm, LendingTermUnit};

pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";
pub(crate) const COMPANY: &str = "pty_01jv000000e00800000000000j";

pub(crate) const WALLET: &str = "wal_01m8qedc00e008000000000001";

pub(crate) fn xaf() -> Currency {
    Currency::parse("XAF").unwrap()
}

pub(crate) fn ppm(parts: i32) -> Ppm {
    Ppm::new(parts).unwrap()
}

/// The product of the samples.
pub(crate) fn product(code: &str) -> Product {
    Product {
        code: code.to_owned(),
        version: 1,
        open: true,
        kind: LendingProductKind::Instalment,
        currency: xaf(),
        amount_min: 10_000,
        amount_max: 1_000_000,
        term_min: 3,
        term_max: 12,
        term_unit: LendingTermUnit::Months,
        rhythm: LendingRhythm::Monthly,
        interest: LendingInterestMethod::Declining,
        yearly_rate: ppm(240_000),
        fixed_fee: 0,
        markup: Ppm::ZERO,
        day_count: DayCount::Actual365,
        fees: Vec::new(),
        penalty_daily: ppm(1_000),
        penalty_cap: ppm(100_000),
        cancellation_days: 14,
        min_age: 18,
        levels: vec![1, 2, 3],
        segments: vec!["retail".to_owned()],
        channels: ["app", "ussd", "business"].map(str::to_owned).to_vec(),
        questions: vec!["household".to_owned()],
        exposure_group: "personal".to_owned(),
        exposure_max: 5_000_000,
        interest_on_penalty: false,
    }
}

pub(crate) fn terms() -> Terms {
    let dialled = Product {
        channels: vec!["ussd".to_owned()],
        ..product("dialled")
    };
    Terms {
        products: vec![product("classic"), dialled, product("second")],
        caps: Caps {
            yearly_cost_max: None,
            penalty_daily_max: ppm(5_000),
            penalty_cap: ppm(100_000),
            fees_max: ppm(100_000),
            cancellation_min_days: 7,
            interest_on_penalty: false,
        },
        cost_method: CostMethod::Effective,
        store_rules: vec![StoreRule {
            store: "iphone".to_owned(),
            cost_above: Some(ppm(360_000)),
            repaid_within_days: Some(60),
        }],
        majority_age: 18,
        lifetime_days: 30,
        first_due_min: 15,
        first_due_max: 45,
        exposure_limits: vec![(xaf(), 5_000_000)],
    }
}

fn facts(age: Option<u16>) -> Facts {
    Facts {
        active: true,
        age,
        level: 2,
        segments: vec!["retail".to_owned()],
    }
}

pub(crate) struct State {
    pub(crate) terms: Option<Terms>,
    pub(crate) facts: BTreeMap<String, Facts>,
    /// The persons who may act for the company.
    pub(crate) mandated: Vec<String>,
    pub(crate) store: Option<String>,
    /// Consent by purpose; a purpose without an entry gets no answer.
    pub(crate) consents: BTreeMap<&'static str, bool>,
    pub(crate) owns_target: Option<bool>,
    pub(crate) missing: Option<Vec<String>>,
    pub(crate) risk: Option<RiskAnswer>,
    pub(crate) bureau: Option<()>,
    pub(crate) history: Option<()>,
    pub(crate) takes_messages: bool,
    /// What was asked of the bureau and of the movements, and the messages sent.
    pub(crate) reports: Vec<ApplicationId>,
    pub(crate) reads: usize,
    pub(crate) messages: Vec<(ApplicationId, i32, Vec<String>)>,
}

#[derive(Clone)]
pub(crate) struct Fakes(Arc<Mutex<State>>);

impl Default for Fakes {
    fn default() -> Self {
        let parties = [(PERSON, Some(30)), (OTHER, Some(40)), (COMPANY, None)];
        Self(Arc::new(Mutex::new(State {
            terms: Some(terms()),
            facts: parties
                .map(|(party, age)| (party.to_owned(), facts(age)))
                .into(),
            mandated: vec![PERSON.to_owned()],
            store: Some("android".to_owned()),
            consents: [("bureau_request", true), ("credit_assessment", true)].into(),
            owns_target: Some(true),
            missing: Some(Vec::new()),
            risk: Some(RiskAnswer::Allow),
            bureau: Some(()),
            history: Some(()),
            takes_messages: true,
            reports: Vec::new(),
            reads: 0,
            messages: Vec::new(),
        })))
    }
}

impl Fakes {
    pub(crate) fn get(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    pub(crate) fn change_terms(&self, change: impl FnOnce(&mut Terms)) {
        change(self.get().terms.as_mut().unwrap());
    }

    pub(crate) fn change_facts(&self, party: &str, change: impl FnOnce(&mut Facts)) {
        change(self.get().facts.get_mut(party).unwrap());
    }
}

impl Catalogue for Fakes {
    fn terms(&self) -> Later<'_, Option<Arc<Terms>>> {
        let terms = self.get().terms.clone().map(Arc::new);
        Box::pin(ready(terms))
    }
}

impl Parties for Fakes {
    fn facts(&self, party: PartyId) -> Later<'_, Option<Facts>> {
        let found = self.get().facts.get(&party.to_string()).cloned();
        Box::pin(ready(found))
    }

    fn check_right(&self, person: PartyId, _: PartyId, _: &'static str) -> Later<'_, Right> {
        let held = self.get().mandated.contains(&person.to_string());
        let right = if held {
            Right::Held
        } else {
            Right::Refused(parties::PartyError::NoRightToAct)
        };
        Box::pin(ready(right))
    }

    fn owns_target<'a>(&'a self, _: PartyId, _: &'a str) -> Later<'a, Option<bool>> {
        Box::pin(ready(self.get().owns_target))
    }

    fn missing_documents<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a [String],
    ) -> Later<'a, Option<Vec<String>>> {
        Box::pin(ready(self.get().missing.clone()))
    }
}

impl Consent for Fakes {
    fn given(&self, _: PartyId, purpose: &'static str) -> Later<'_, Option<bool>> {
        let given = self.get().consents.get(purpose).copied();
        Box::pin(ready(given))
    }
}

impl Risk for Fakes {
    fn decide(&self, _: RiskAsk) -> Later<'_, Option<RiskAnswer>> {
        Box::pin(ready(self.get().risk))
    }
}

impl Bureau for Fakes {
    fn request_report(&self, application: ApplicationId, _: PartyId) -> Later<'_, Option<()>> {
        let mut state = self.get();
        state.reports.push(application);
        Box::pin(ready(state.bureau))
    }
}

impl History for Fakes {
    fn read(&self, _: PartyId) -> Later<'_, Option<()>> {
        let mut state = self.get();
        state.reads = state.reads.saturating_add(1);
        Box::pin(ready(state.history))
    }
}

impl Notices for Fakes {
    fn documents_missing<'a>(
        &'a self,
        application: ApplicationId,
        _: PartyId,
        number: i32,
        documents: &'a [String],
    ) -> Later<'a, bool> {
        let mut state = self.get();
        let taken = state.takes_messages;
        if taken {
            state
                .messages
                .push((application, number, documents.to_vec()));
        }
        Box::pin(ready(taken))
    }
}

impl Stores for Fakes {
    fn store(&self, _: DeviceId) -> Later<'_, Option<String>> {
        let store = self.get().store.clone();
        Box::pin(ready(store))
    }
}
