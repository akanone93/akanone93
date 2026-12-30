// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other parts, as a test lets them answer.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use insights::{
    Answer, Balance, BureauReport, CategoryRules, Consented, Counterparty, Direction, Entry,
    EntryKind, EntryPage, EntryState, Holding, Others, OwnAccount, Source, Unavailable, Upcoming,
    UpcomingSource,
};
use kit_ids::{CalendarDate, ConsentId, Instant, PartyId};
use kit_money::{Currency, Money};

pub(crate) const ACCOUNT: &str = "wal_01jv000000e00800000000000a";
pub(crate) const RECORD: &str = "cns_01jv000000e00800000000000a";
pub(crate) const NEXT_RECORD: &str = "cns_01jv000000e00800000000000g";

/// A completed payment of this amount to one shop, on this day.
pub(crate) fn entry(n: u32, amount: i64, day: &str) -> Entry {
    Entry {
        id: entry_id(n),
        account: ACCOUNT.to_owned(),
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
    /// The history service does not answer.
    pub(crate) history_silent: bool,
    pub(crate) consent_hangs: bool,
    /// Nothing: the accounts do not answer.
    pub(crate) accounts: Option<Vec<OwnAccount>>,
    /// What the consent says once the accounts were asked: it was withdrawn meanwhile.
    pub(crate) after_accounts: Option<Consented>,
    pub(crate) upcoming: Vec<Upcoming>,
    pub(crate) silent_sources: Vec<Source>,
    /// Sources that never answer.
    pub(crate) slow_sources: Vec<Source>,
    pub(crate) forecasts_off: Vec<Money>,
    /// Nothing: the answer is that no consent can be told.
    pub(crate) bureau_consent: Option<bool>,
    /// Nothing: the bureau does not answer.
    pub(crate) report: Option<BureauReport>,
    /// The bureau never answers.
    pub(crate) bureau_slow: bool,
    /// The requests that reached the bureau.
    pub(crate) bureau_asked: Vec<String>,
    /// The consent ends while this source is asked.
    pub(crate) ends_at: Option<Source>,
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
        if said.consent_hangs {
            return Box::pin(core::future::pending());
        }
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
        if said.history_silent {
            return ready(None);
        }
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

    fn accounts(&self, _: PartyId) -> Answer<'_, Vec<OwnAccount>> {
        let mut said = self.said();
        if let Some(later) = said.after_accounts.take() {
            said.consent = Some(later);
        }
        ready(said.accounts.clone())
    }

    fn forecast_off(&self, _: Currency, median: Money) -> Answer<'_, ()> {
        self.said().forecasts_off.push(median);
        ready(Some(()))
    }

    fn bureau_consent(&self, _: PartyId) -> Answer<'_, bool> {
        ready(self.said().bureau_consent)
    }

    fn bureau_report<'a>(&'a self, _: PartyId, request: &'a str) -> Answer<'a, BureauReport> {
        let mut said = self.said();
        said.bureau_asked.push(request.to_owned());
        if said.bureau_slow {
            return Box::pin(core::future::pending());
        }
        ready(said.report.clone())
    }

    fn erasure_late(&self, party: PartyId, _: Instant) -> Answer<'_, ()> {
        self.said().alerts.push(party);
        ready(Some(()))
    }
}

/// One of the three sources of upcoming items.
pub(crate) struct Named(pub(crate) Source, pub(crate) std::sync::Arc<StandIn>);

impl UpcomingSource for Named {
    fn list_upcoming(&self, _: PartyId, _: CalendarDate) -> Answer<'_, Vec<Upcoming>> {
        let mut said = self.1.said();
        if said.ends_at == Some(self.0) {
            said.consent = Some(Consented::No);
        }
        if said.slow_sources.contains(&self.0) {
            return Box::pin(core::future::pending());
        }
        if said.silent_sources.contains(&self.0) {
            return ready(None);
        }
        let due = if self.0 == Source::Lending {
            said.upcoming.clone()
        } else {
            Vec::new()
        };
        ready(Some(due))
    }
}

/// An account with this balance of now.
pub(crate) fn account(id: &str, minor: i64) -> OwnAccount {
    OwnAccount {
        id: id.to_owned(),
        holding: Holding::Wallet,
        balance: Some(Balance {
            amount: Money::new(Currency::parse("XAF").unwrap(), minor),
            current: true,
        }),
    }
}
