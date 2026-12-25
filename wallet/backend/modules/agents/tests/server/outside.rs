// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other modules of the tests: answers that a test sets, and what was asked.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use agents::{
    Answer, Application, Balance, Course, Outside, Purpose, Quote, QuoteAsk, Relation, Unanswered,
    Values,
};
use kit_contract::Principal;
use kit_ids::{ApplicationId, Instant, PartyId, StaffId, WalletId};

use crate::seed;

#[derive(Default)]
pub(crate) struct State {
    /// Questions that get no answer, by name.
    pub(crate) silent: BTreeSet<&'static str>,
    /// Every call that changes something elsewhere.
    pub(crate) calls: Vec<String>,
    pub(crate) application: Option<Application>,
    pub(crate) elsewhere: bool,
    pub(crate) related_staff: bool,
    pub(crate) hit: bool,
    pub(crate) no_right: bool,
    pub(crate) balances: BTreeMap<String, i64>,
    pub(crate) wallets: BTreeMap<String, WalletId>,
    pub(crate) unverified: bool,
    pub(crate) ussd_number: bool,
    pub(crate) score: u32,
    pub(crate) fee: i64,
    pub(crate) values: Option<Values>,
}

#[derive(Clone, Default)]
pub(crate) struct Fake(pub(crate) Arc<Mutex<State>>);

impl Fake {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn ask<T>(&self, name: &'static str, answer: impl FnOnce(&mut State) -> T) -> Answer<T> {
        let mut state = self.state();
        if state.silent.contains(name) {
            return Err(Unanswered);
        }
        Ok(answer(&mut state))
    }

    fn told(&self, name: &'static str, what: String) -> Answer<()> {
        self.ask(name, |s| s.calls.push(format!("{name} {what}")))
    }
}

impl Outside for Fake {
    async fn values(&self) -> Answer<Values> {
        self.ask("values", |s| s.values.clone().unwrap_or_else(seed::values))
    }
    async fn application(&self, _: ApplicationId) -> Answer<Option<Application>> {
        self.ask("application", |s| s.application)
    }
    async fn serves_elsewhere(&self, _: PartyId) -> Answer<bool> {
        self.ask("elsewhere", |s| s.elsewhere)
    }
    async fn own_record(&self, _: StaffId, _: PartyId) -> Answer<bool> {
        self.ask("own_record", |s| s.related_staff)
    }
    async fn screened_clear(&self, _: PartyId) -> Answer<bool> {
        self.ask("screen", |s| !s.hit)
    }
    async fn has_right(&self, _: PartyId, _: &str, _: &str) -> Answer<bool> {
        self.ask("right", |s| !s.no_right)
    }
    async fn relate(&self, relation: Relation, from: &str, to: &str) -> Answer<()> {
        self.told("relate", format!("{relation:?} {from} {to}"))
    }
    async fn unrelate(&self, relation: Relation, from: &str, to: &str) -> Answer<()> {
        self.told("unrelate", format!("{relation:?} {from} {to}"))
    }
    async fn registered_number(&self, _: PartyId, _: &str) -> Answer<bool> {
        self.ask("number", |s| s.ussd_number)
    }
    async fn open_wallet(&self, owner: &str, purpose: Purpose) -> Answer<WalletId> {
        self.told("open_wallet", format!("{purpose:?} {owner}"))?;
        let key = format!("{purpose:?} {owner}");
        self.ask("open_wallet", |s| {
            let next = s.wallets.len() + 1;
            *s.wallets.entry(key).or_insert_with(|| seed::wallet(next))
        })
    }
    async fn restrict(&self, wallet: WalletId, _: Purpose, on: bool) -> Answer<()> {
        self.told("restrict", format!("{wallet} {on}"))
    }
    async fn balance(&self, wallet: WalletId) -> Answer<Balance> {
        self.ask("balance", |s| Balance {
            available_minor: s.balances.get(&wallet.to_string()).copied().unwrap_or(0),
            as_of: seed::now(),
            stale: false,
        })
    }
    async fn course(&self, _: &str) -> Answer<Option<Course>> {
        self.ask("course", |_| {
            Some(Course {
                version: "v1".to_owned(),
                languages: vec!["en".to_owned()],
                questions: vec!["q1".to_owned()],
            })
        })
    }
    async fn grade(&self, version: &str, _: &[(String, String)]) -> Answer<Option<u32>> {
        self.ask("grade", |s| (version == "v1").then_some(s.score))
    }
    async fn verified_account(&self, _: PartyId, _: &str) -> Answer<bool> {
        self.ask("account", |s| !s.unverified)
    }
    async fn end_payout_account(
        &self,
        pass: &Principal,
        destination: &str,
    ) -> Answer<Option<Instant>> {
        self.told("settlement", format!("{} {destination}", pass.name()))?;
        Ok(Some(seed::now()))
    }
    async fn quote(&self, ask: QuoteAsk) -> Answer<Option<Quote>> {
        self.told("quote", format!("{} {}", ask.from, ask.amount_minor))?;
        self.ask("quote", |s| {
            Some(Quote {
                id: "00000000-0000-4000-8000-000000000077".to_owned(),
                fee_minor: s.fee,
                tax_minor: 0,
            })
        })
    }
}
