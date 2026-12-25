// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other parts, as a test lets them answer.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use insights::{
    Answer, CategoryRules, Consented, Counterparty, Direction, Entry, EntryKind, EntryPage,
    EntryState, Others, Unavailable,
};
use kit_ids::{CalendarDate, ConsentId, Instant, PartyId};
use kit_money::{Currency, Money};

pub(crate) const RECORD: &str = "cns_01jv000000e00800000000000a";
pub(crate) const NEXT_RECORD: &str = "cns_01jv000000e00800000000000g";

/// A completed payment of this amount to one shop, on this day.
pub(crate) fn entry(n: u32, amount: i64, day: &str) -> Entry {
    Entry {
        id: entry_id(n),
        movement_type: "wallet.payment".to_owned(),
        state: EntryState::Completed,
        direction: Direction::Out,
        amount: Money::new(Currency::parse("XAF").unwrap(), amount),
        booked_on: CalendarDate::parse(day).unwrap(),
        counterparty: Some(Counterparty::Outside("shop-1".to_owned())),
        merchant_category: None,
        biller_kind: None,
        payee: None,
        label: None,
        kind: EntryKind::Plain,
    }
}

pub(crate) fn entry_id(n: u32) -> String {
    format!("019b0000-0000-7000-8000-{n:012}")
}

fn table(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
    let rows = rows.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned()));
    rows.collect()
}

pub(crate) fn rules() -> CategoryRules {
    CategoryRules {
        version: 1,
        movement_types: table(&[("salary.credit", "income.salary")]),
        merchant_categories: table(&[("5411", "food.groceries"), ("5999", "shopping.general")]),
        biller_kinds: table(&[("power", "utilities.electricity")]),
        payees: table(&[("school", "education.school_fees")]),
        words: table(&[("taxi", "transport.taxi"), ("bonus", "income.other_income")]),
    }
}

#[derive(Default)]
pub(crate) struct Said {
    /// Nothing: the service is silent.
    pub(crate) consent: Option<Consented>,
    /// Answers that come before `consent`, one for each call.
    pub(crate) consent_first: Vec<Option<Consented>>,
    pub(crate) minor: Option<bool>,
    /// The history in the order in which it is delivered.
    pub(crate) history: Vec<Entry>,
    pub(crate) alerts: Vec<PartyId>,
}

pub(crate) struct StandIn(Mutex<Said>);

pub(crate) fn yes(record: &str) -> Consented {
    Consented::Yes {
        record: ConsentId::parse(record).unwrap(),
        by_guardian: false,
    }
}

impl StandIn {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Said {
            consent: Some(yes(RECORD)),
            minor: Some(false),
            ..Said::default()
        }))
    }

    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn ready<'a, T: Send + 'a>(answer: Option<T>) -> Answer<'a, T> {
    Box::pin(core::future::ready(answer.ok_or(Unavailable)))
}

impl Others for StandIn {
    fn consent(&self, _: PartyId) -> Answer<'_, Consented> {
        let mut said = self.said();
        if said.consent_first.is_empty() {
            ready(said.consent)
        } else {
            ready(said.consent_first.remove(0))
        }
    }

    fn minor(&self, _: PartyId) -> Answer<'_, bool> {
        ready(self.said().minor)
    }

    fn entries<'a>(
        &'a self,
        _: PartyId,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, EntryPage> {
        let said = self.said();
        let from: usize = cursor.map_or(0, |cursor| cursor.parse().unwrap());
        let limit = usize::try_from(limit).unwrap();
        let entries: Vec<Entry> = said
            .history
            .iter()
            .skip(from)
            .take(limit)
            .cloned()
            .collect();
        let next = from + entries.len();
        ready(Some(EntryPage {
            more: next < said.history.len(),
            cursor: Some(next.to_string()),
            entries,
        }))
    }

    fn erasure_late(&self, party: PartyId, _: Instant) -> Answer<'_, ()> {
        self.said().alerts.push(party);
        ready(Some(()))
    }
}
